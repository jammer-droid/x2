use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

mod reliable;

use crate::error::{Error, Result};
use crate::net::{Delivery, DisconnectReason, Event, PeerId, PeerSender};
use bytes::Bytes;
use reliable::{
    Control, Msg, MsgDeduplicator, OrderedRecvBuffer, Packet, RecvAckState, ReliableConfig,
    ReliableSender,
};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::warn;

pub const MAX_PACKET_SIZE: usize = 1200;

/// rnet u6-ordered에서 쓰던 값
const RELIABLE: ReliableConfig = ReliableConfig {
    initial_rto: Duration::from_millis(150),
    min_rto: Duration::from_millis(50),
    max_rto: Duration::from_secs(1),
    max_retries: 20,
};

struct Peer {
    conn_id: u32,
    last_seen: Instant,
    recv_ack: RecvAckState,
    sender: ReliableSender,
    ordered: OrderedRecvBuffer,
    dedup: MsgDeduplicator,
}

impl Peer {
    fn new(conn_id: u32, now: Instant) -> Self {
        Self {
            conn_id,
            last_seen: now,
            recv_ack: RecvAckState::new(),
            sender: ReliableSender::new(&RELIABLE),
            ordered: OrderedRecvBuffer::default(),
            dedup: MsgDeduplicator::default(),
        }
    }

    /// 새 메시지와 RTO가 지난 메시지를 패킷으로 만든다.
    /// 보낼 메시지가 없고 need_ack이면 ack만 담은 패킷을 하나 만든다.
    fn poll(&mut self, now: Instant, need_ack: bool) -> Result<Vec<Bytes>, DisconnectReason> {
        let (ack, ack_bits) = self.recv_ack.to_header_ack();
        let mut packets = self.sender.poll_packets(now, ack, ack_bits)?;
        if packets.is_empty() && need_ack {
            packets.push(self.sender.build_ack_only(ack, ack_bits));
        }
        Ok(packets)
    }

    /// 받은 메시지 중 앱에 올릴 payload를 순서대로 돌려준다.
    /// ReliableOrdered는 빠진 번호가 채워질 때까지 붙잡고, ReliableUnordered는 중복만 거른다.
    fn receive(&mut self, msgs: Vec<Msg>) -> Vec<Bytes> {
        let mut payloads = Vec::new();
        for msg in msgs {
            match msg.delivery {
                Delivery::ReliableOrdered => {
                    payloads.extend(self.ordered.push(msg.msg_id, msg.payload));
                }
                Delivery::ReliableUnordered => {
                    if self.dedup.accept(msg.msg_id) {
                        payloads.push(msg.payload);
                    }
                }
                Delivery::Unreliable => payloads.push(msg.payload),
            }
        }
        payloads
    }
}

struct PeerTable {
    peers: HashMap<SocketAddr, Peer>,
    timeout: Duration,
}

impl PeerTable {
    fn new(timeout: Duration) -> Self {
        Self {
            peers: HashMap::new(),
            timeout,
        }
    }

    /// 새 연결을 등록한다. 같은 주소에 있던 연결 상태는 버린다.
    fn insert(&mut self, addr: SocketAddr, conn_id: u32, now: Instant) {
        self.peers.insert(addr, Peer::new(conn_id, now));
    }

    /// 연결된 주소면 last_seen을 갱신하고 peer를 돌려준다.
    fn touch(&mut self, addr: SocketAddr, now: Instant) -> Option<&mut Peer> {
        let peer = self.peers.get_mut(&addr)?;
        peer.last_seen = now;
        Some(peer)
    }

    fn remove_expired(&mut self, now: Instant) -> Vec<SocketAddr> {
        let expired = self
            .peers
            .iter()
            .filter_map(|(addr, peer)| {
                if now.duration_since(peer.last_seen) >= self.timeout {
                    Some(*addr)
                } else {
                    None
                }
            })
            .collect();

        for addr in &expired {
            self.peers.remove(addr);
        }

        expired
    }
}

async fn send_packets(
    socket: &UdpSocket,
    addr: SocketAddr,
    packets: impl IntoIterator<Item = Bytes>,
) {
    for packet in packets {
        if let Err(e) = socket.send_to(&packet, addr).await {
            warn!(peer = %addr, error = %e, "send failed");
        }
    }
}

/// shutdown이 끝날 때까지 connect를 받고 연결된 peer와 패킷을 주고받는다.
/// connect를 받으면 accept로 답하고 Connected를 보낸다. 연결되지 않은 주소의 데이터와 형식이 틀린 datagram은 버린다.
pub async fn serve<F: Future>(
    socket: UdpSocket,
    events: mpsc::UnboundedSender<Event>,
    shutdown: F,
    timeout: Duration,
    tick_interval: Duration,
) -> Result<()> {
    run(socket, events, shutdown, timeout, tick_interval, None).await
}

/// server에 connect를 tick마다 보내고, accept를 받으면 Connected를 보낸 뒤 serve와 같이 주고받는다.
/// timeout 안에 accept가 없으면 Error::Timeout을 돌려준다. 연결이 끊기거나 shutdown이 끝나면 Ok로 끝난다.
pub async fn connect<F: Future>(
    socket: UdpSocket,
    server: SocketAddr,
    events: mpsc::UnboundedSender<Event>,
    shutdown: F,
    timeout: Duration,
    tick_interval: Duration,
) -> Result<()> {
    let mut shutdown = std::pin::pin!(shutdown);
    // 같은 주소에서 다시 연결해도 상대가 새 연결로 알아보도록 연결마다 다른 값을 쓴다.
    let conn_id = RandomState::new().build_hasher().finish() as u32;
    let connect = Control::Connect.encode(conn_id);
    let deadline = Instant::now() + timeout;
    let mut interval = tokio::time::interval(tick_interval);
    let mut buf = [0u8; MAX_PACKET_SIZE];

    loop {
        tokio::select! {
            _ = interval.tick() => {
                if Instant::now() >= deadline {
                    return Err(Error::Timeout);
                }
                socket.send_to(&connect, server).await?;
            }
            res = socket.recv_from(&mut buf) => {
                let (len, addr) = res?;
                let accepted = Packet::decode(&buf[..len])
                    .is_ok_and(|packet| packet == Packet::Control(Control::Accept, conn_id));
                if addr == server && accepted {
                    break;
                }
            }
            _ = &mut shutdown => return Ok(()),
        }
    }

    run(
        socket,
        events,
        shutdown,
        timeout,
        tick_interval,
        Some((server, conn_id)),
    )
    .await
}

/// server가 None이면 connect를 받는다.
/// Some이면 그 상대와 연결된 상태로 시작하고, connect는 받지 않으며, 그 연결이 끊기면 끝난다.
///
/// 신뢰 메시지는 ack가 올 때까지 tick마다 RTO를 확인해 다시 보낸다.
/// tick마다 보낼 것이 없는 peer에는 ack만 담은 패킷을 보내 heartbeat를 겸한다.
/// disconnect를 받은 peer, timeout 동안 패킷이 없던 peer, 재시도 한도를 넘긴 peer,
/// shutdown 때 남아 있던 peer에는 Disconnected를 보낸다.
async fn run<F: Future>(
    socket: UdpSocket,
    events: mpsc::UnboundedSender<Event>,
    shutdown: F,
    timeout: Duration,
    tick_interval: Duration,
    server: Option<(SocketAddr, u32)>,
) -> Result<()> {
    tokio::pin!(shutdown);

    let mut table = PeerTable::new(timeout);
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<(SocketAddr, Delivery, Bytes)>();
    let mut buf = [0u8; MAX_PACKET_SIZE];
    let mut interval = tokio::time::interval(tick_interval);
    let mut failed: Vec<(SocketAddr, DisconnectReason)> = Vec::new();

    // events가 닫혔으면 앱이 끝난 것이므로 같이 끝낸다.
    if let Some((addr, conn_id)) = server {
        table.insert(addr, conn_id, Instant::now());
        let tx = PeerSender::udp(addr, out_tx.clone());
        if events
            .send(Event::Connected {
                peer: PeerId::Udp(addr),
                tx,
            })
            .is_err()
        {
            return Ok(());
        }
    }

    loop {
        tokio::select! {
            res = socket.recv_from(&mut buf) => {
                let (len, addr) = res?;
                let packet = match Packet::decode(&buf[..len]) {
                    Ok(packet) => packet,
                    Err(e) => {
                        warn!(peer = %addr, error = %e, "malformed packet");
                        continue;
                    }
                };
                let now = Instant::now();
                match packet {
                    Packet::Control(Control::Connect, conn_id) if server.is_none() => {
                        match table.peers.get(&addr) {
                            // accept가 유실돼 같은 connect가 다시 왔다. accept만 다시 보낸다.
                            Some(peer) if peer.conn_id == conn_id => {}
                            existing => {
                                // 같은 주소에서 새 conn_id가 오면 상대가 다시 시작한 것이다. 이전 연결은 끊는다.
                                if existing.is_some()
                                    && events.send(Event::Disconnected { peer: PeerId::Udp(addr), reason: DisconnectReason::Replaced }).is_err()
                                {
                                    return Ok(());
                                }
                                table.insert(addr, conn_id, now);
                                let tx = PeerSender::udp(addr, out_tx.clone());
                                if events.send(Event::Connected { peer: PeerId::Udp(addr), tx }).is_err() {
                                    return Ok(());
                                }
                            }
                        }
                        send_packets(&socket, addr, [Control::Accept.encode(conn_id)]).await;
                    }
                    Packet::Control(Control::Disconnect, conn_id) => {
                        if table.peers.get(&addr).is_some_and(|peer| peer.conn_id == conn_id) {
                            table.peers.remove(&addr);
                            if events.send(Event::Disconnected { peer: PeerId::Udp(addr), reason: DisconnectReason::Remote }).is_err() {
                                return Ok(());
                            }
                        }
                    }
                    // 연결을 맺은 뒤 늦게 온 accept, connect를 받지 않는 쪽에 온 connect
                    Packet::Control(..) => {}
                    Packet::Data(header, msgs) => {
                        let Some(peer) = table.touch(addr, now) else {
                            continue;
                        };
                        peer.recv_ack.on_recv(header.seq);
                        peer.sender.on_ack(header.ack, header.ack_bits, now);
                        // 메시지가 든 패킷은 바로 ack한다. ack만 든 패킷에도 ack하면 양쪽이 끝없이 주고받는다.
                        match peer.poll(now, !msgs.is_empty()) {
                            Ok(packets) => send_packets(&socket, addr, packets).await,
                            Err(reason) => failed.push((addr, reason)),
                        }
                        for payload in peer.receive(msgs) {
                            if events.send(Event::Message { peer: PeerId::Udp(addr), payload }).is_err() {
                                return Ok(());
                            }
                        }
                    }
                }
            }
            Some((addr, delivery, payload)) = out_rx.recv() => {
                let Some(peer) = table.peers.get_mut(&addr) else {
                    continue;
                };
                peer.sender.enqueue(delivery, payload);
                match peer.poll(Instant::now(), false) {
                    Ok(packets) => send_packets(&socket, addr, packets).await,
                    Err(reason) => failed.push((addr, reason)),
                }
            }
            _ = interval.tick() => {
                let now = Instant::now();
                for addr in table.remove_expired(now) {
                    if events.send(Event::Disconnected { peer: PeerId::Udp(addr), reason: DisconnectReason::Timeout }).is_err() {
                        return Ok(());
                    }
                }
                for (addr, peer) in &mut table.peers {
                    match peer.poll(now, true) {
                        Ok(packets) => send_packets(&socket, *addr, packets).await,
                        Err(reason) => failed.push((*addr, reason)),
                    }
                }
            }
            _ = &mut shutdown => {
                // 남은 peer에 disconnect를 한 번 보내고, TCP처럼 앱에도 Disconnected를 보낸다 (ADR 0002).
                // disconnect가 유실되면 상대는 자기 timeout으로 끊는다.
                for (addr, peer) in &table.peers {
                    send_packets(&socket, *addr, [Control::Disconnect.encode(peer.conn_id)]).await;
                    let _ = events.send(Event::Disconnected { peer: PeerId::Udp(*addr), reason: DisconnectReason::Shutdown });
                }
                return Ok(());
            }
        }
        for (addr, reason) in failed.drain(..) {
            table.peers.remove(&addr);
            if events
                .send(Event::Disconnected {
                    peer: PeerId::Udp(addr),
                    reason,
                })
                .is_err()
            {
                return Ok(());
            }
        }
        if server.is_some() && table.peers.is_empty() {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;
    use reliable::PacketHeader;

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    #[test]
    fn test_touch_refreshes_only_connected_peers() {
        let addr1 = addr(10001);
        let addr2 = addr(10002);
        let mut table = PeerTable::new(Duration::from_secs(5));
        let t0 = Instant::now();

        table.insert(addr1, 1, t0);
        assert!(table.touch(addr1, t0).is_some());
        assert!(table.touch(addr2, t0).is_none());
    }

    #[test]
    fn test_expired_boundary() {
        let addr1 = addr(10001);
        let mut table = PeerTable::new(Duration::from_millis(200)); // expired at 200
        let t0 = Instant::now();
        table.insert(addr1, 1, t0); // t = 0

        let res = table.remove_expired(t0 + Duration::from_millis(199)); // t = 199
        assert!(res.is_empty());

        let t200 = t0 + Duration::from_millis(200); // t = 200
        let res = table.remove_expired(t200);
        assert_eq!(res, vec![addr1]);
        assert!(table.peers.is_empty());
        assert!(table.remove_expired(t200).is_empty());
    }

    #[test]
    fn test_partial_peer_touch() {
        let mut table = PeerTable::new(Duration::from_millis(200));
        let addr1 = addr(10001);
        let addr2 = addr(10002);
        let t0 = Instant::now();

        table.insert(addr1, 1, t0);
        table.insert(addr2, 2, t0);

        let t101 = t0 + Duration::from_millis(101); // t = 101
        assert!(table.remove_expired(t101).is_empty());

        assert!(table.touch(addr1, t101).is_some()); // renew addr1 at t = 101

        let t201 = t0 + Duration::from_millis(201); // t = 201
        let expired = table.remove_expired(t201);
        assert_eq!(expired, vec![addr2]);
        assert!(table.peers.len() == 1 && table.peers.contains_key(&addr1));

        let t301 = t0 + Duration::from_millis(301); // t = 301
        let expired = table.remove_expired(t301);
        assert_eq!(expired, vec![addr1]);
        assert!(table.peers.is_empty());
    }

    #[test]
    fn test_multiple_peers_expire_together() {
        let mut table = PeerTable::new(Duration::from_millis(200));
        let addr1 = addr(10001);
        let addr2 = addr(10002);
        let t0 = Instant::now();

        table.insert(addr1, 1, t0);
        table.insert(addr2, 2, t0);

        let expired = table.remove_expired(t0 + Duration::from_millis(200));
        assert_eq!(expired.len(), 2);
        assert!(expired.contains(&addr1));
        assert!(expired.contains(&addr2));
        assert!(table.peers.is_empty());
    }

    #[test]
    fn test_touch_after_expire_needs_new_connect() {
        let mut table = PeerTable::new(Duration::from_millis(200));
        let addr1 = addr(10001);
        let t0 = Instant::now();

        table.insert(addr1, 1, t0);

        let expired = table.remove_expired(t0 + Duration::from_millis(200)); // t = 200
        assert_eq!(expired, vec![addr1]);
        assert!(
            table
                .touch(addr1, t0 + Duration::from_millis(400))
                .is_none()
        );
    }

    async fn spawn_serve(
        timeout: Duration,
        tick_interval: Duration,
    ) -> (
        SocketAddr,
        mpsc::UnboundedReceiver<Event>,
        tokio::sync::oneshot::Sender<()>,
        tokio::task::JoinHandle<Result<()>>,
    ) {
        let server_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server_addr = server_sock.local_addr().unwrap();
        let (events_tx, events_rx) = mpsc::unbounded_channel();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();

        let handle = tokio::spawn(serve(
            server_sock,
            events_tx,
            async move {
                let _ = shutdown_rx.await;
            },
            timeout,
            tick_interval,
        ));

        (server_addr, events_rx, shutdown_tx, handle)
    }

    async fn recv_event(events_rx: &mut mpsc::UnboundedReceiver<Event>) -> Option<Event> {
        tokio::time::timeout(Duration::from_secs(1), events_rx.recv())
            .await
            .expect("timed out waiting for event")
    }

    async fn expect_connected(events_rx: &mut mpsc::UnboundedReceiver<Event>) -> PeerSender {
        match recv_event(events_rx).await.unwrap() {
            Event::Connected { tx, .. } => tx,
            _ => panic!("expected Event::Connected"),
        }
    }

    async fn assert_no_event(events_rx: &mut mpsc::UnboundedReceiver<Event>) {
        let res = tokio::time::timeout(Duration::from_millis(100), events_rx.recv()).await;
        assert!(res.is_err(), "unexpected event");
    }

    fn encode(header: PacketHeader, msgs: &[Msg]) -> BytesMut {
        let mut buf = BytesMut::new();
        Msg::encode_packet(&header, msgs, &mut buf).unwrap();
        buf
    }

    /// 테스트 클라이언트가 보내는 Unreliable 메시지 하나짜리 패킷. 서버에게 받은 패킷이 없다고 ack한다.
    fn data(seq: u16, payload: &'static [u8]) -> BytesMut {
        encode(
            PacketHeader::new(seq, u16::MAX, 0),
            &[Msg {
                delivery: Delivery::Unreliable,
                msg_id: 0,
                payload: Bytes::from_static(payload),
            }],
        )
    }

    /// wait 안에 keep이 고른 패킷이 오면 돌려준다. 고르지 않은 패킷은 건너뛴다.
    async fn recv_packet(
        sock: &UdpSocket,
        wait: Duration,
        keep: impl Fn(&Packet) -> bool,
    ) -> Option<Packet> {
        let mut buf = [0u8; MAX_PACKET_SIZE];
        tokio::time::timeout(wait, async {
            loop {
                let n = sock.recv(&mut buf).await.unwrap();
                let packet = Packet::decode(&buf[..n]).unwrap();
                if keep(&packet) {
                    return packet;
                }
            }
        })
        .await
        .ok()
    }

    /// 메시지가 든 데이터 패킷만 돌려준다. ack만 든 패킷(즉시 ack, heartbeat)은 건너뛴다.
    async fn recv_msgs(sock: &UdpSocket, wait: Duration) -> Option<(PacketHeader, Vec<Msg>)> {
        let packet = recv_packet(
            sock,
            wait,
            |p| matches!(p, Packet::Data(_, msgs) if !msgs.is_empty()),
        );
        match packet.await? {
            Packet::Data(header, msgs) => Some((header, msgs)),
            _ => unreachable!(),
        }
    }

    async fn client_socket(server_addr: SocketAddr) -> UdpSocket {
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client.connect(server_addr).await.unwrap();
        client
    }

    async fn handshake(client: &UdpSocket, conn_id: u32) {
        client
            .send(&Control::Connect.encode(conn_id))
            .await
            .unwrap();
        let accept = Packet::Control(Control::Accept, conn_id);
        recv_packet(client, Duration::from_secs(1), |p| *p == accept)
            .await
            .expect("timed out waiting for accept");
    }

    #[tokio::test]
    async fn serve_connect_message_and_reply() {
        // tick이 길어서 테스트 동안 heartbeat가 끼어들지 않는다.
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(10), Duration::from_secs(5)).await;

        let client = client_socket(server_addr).await;
        let client_addr = client.local_addr().unwrap();
        handshake(&client, 7).await;

        let tx = match recv_event(&mut events_rx).await.unwrap() {
            Event::Connected { peer, tx } => {
                assert_eq!(peer, PeerId::Udp(client_addr));
                tx
            }
            _ => panic!("expected Event::Connected"),
        };

        client.send(&data(0, b"hello")).await.unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { peer, payload } if peer == PeerId::Udp(client_addr) && payload == "hello"
        ));

        // 메시지가 든 패킷은 바로 ack한다. 다음 heartbeat는 5s 뒤라 1s 안에 오는 ack는 즉시 ack다.
        // serve가 시작할 때 interval의 첫 tick이 heartbeat(ack = u16::MAX)를 먼저 보낼 수 있어 건너뛴다.
        let acks_hello = |p: &Packet| matches!(p, Packet::Data(header, _) if header.ack == 0);
        let ack = recv_packet(&client, Duration::from_secs(1), acks_hello).await;
        assert!(matches!(ack, Some(Packet::Data(_, msgs)) if msgs.is_empty()));

        client.send(&data(1, b"world")).await.unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { payload, .. } if payload == "world"
        ));

        // PeerSender로 보낸 응답이 클라이언트 소켓에 도착한다.
        tx.send(Delivery::Unreliable, Bytes::from_static(b"reply"))
            .unwrap();
        let (header, msgs) = recv_msgs(&client, Duration::from_secs(1))
            .await
            .expect("timed out waiting for reply");
        // 클라이언트의 seq 1과 그 앞의 seq 0을 ack한다.
        assert_eq!((header.ack, header.ack_bits), (1, 0b1));
        assert_eq!(
            msgs,
            vec![Msg {
                delivery: Delivery::Unreliable,
                msg_id: 0,
                payload: Bytes::from_static(b"reply"),
            }]
        );

        // shutdown 시 남은 peer에 disconnect 패킷과 Disconnected를 보내고 종료한다.
        // events sender가 drop되어 그 뒤 recv()는 None을 반환한다.
        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
        let disconnect = Packet::Control(Control::Disconnect, 7);
        assert!(
            recv_packet(&client, Duration::from_secs(1), |p| *p == disconnect)
                .await
                .is_some()
        );
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected { peer, reason: DisconnectReason::Shutdown } if peer == PeerId::Udp(client_addr)
        ));
        assert!(recv_event(&mut events_rx).await.is_none());
    }

    #[tokio::test]
    async fn serve_peer_timeout_and_ignore_send_after_expire() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_millis(80), Duration::from_millis(20)).await;

        let client = client_socket(server_addr).await;
        let client_addr = client.local_addr().unwrap();
        handshake(&client, 1).await;
        let tx = expect_connected(&mut events_rx).await;

        // timeout 경과 후 Disconnected가 발행된다.
        match recv_event(&mut events_rx).await.unwrap() {
            Event::Disconnected { peer, reason } => {
                assert_eq!(peer, PeerId::Udp(client_addr));
                assert_eq!(reason, DisconnectReason::Timeout);
            }
            _ => panic!("expected Event::Disconnected"),
        }

        // 만료된 peer로 보낸 패킷은 송신하지 않고 무시된다.
        let _ = tx.send(Delivery::Unreliable, Bytes::from_static(b"late"));
        assert!(
            recv_msgs(&client, Duration::from_millis(60))
                .await
                .is_none(),
            "expired peer must not receive messages"
        );

        // 만료 뒤에는 데이터를 보내도 버리고, 다시 connect해야 연결된다.
        client.send(&data(0, b"back")).await.unwrap();
        handshake(&client, 2).await;
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Connected { peer, .. } if peer == PeerId::Udp(client_addr)
        ));

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_multiple_peers_route_replies_independently() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client1 = client_socket(server_addr).await;
        handshake(&client1, 1).await;
        let tx1 = expect_connected(&mut events_rx).await;

        let client2 = client_socket(server_addr).await;
        handshake(&client2, 2).await;
        let tx2 = expect_connected(&mut events_rx).await;

        tx1.send(Delivery::Unreliable, Bytes::from_static(b"to-1"))
            .unwrap();
        tx2.send(Delivery::Unreliable, Bytes::from_static(b"to-2"))
            .unwrap();

        let (_, msgs1) = recv_msgs(&client1, Duration::from_secs(1)).await.unwrap();
        assert_eq!(msgs1[0].payload, "to-1");

        let (_, msgs2) = recv_msgs(&client2, Duration::from_secs(1)).await.unwrap();
        assert_eq!(msgs2[0].payload, "to-2");

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_exits_when_events_receiver_dropped() {
        let (server_addr, events_rx, _shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        drop(events_rx);

        let client = client_socket(server_addr).await;
        client.send(&Control::Connect.encode(1)).await.unwrap();

        let res = tokio::time::timeout(Duration::from_secs(1), handle)
            .await
            .expect("serve did not exit after events receiver dropped");
        res.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_drops_malformed_and_unconnected_datagrams() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = client_socket(server_addr).await;

        // 알 수 없는 type, 메시지 len(9)이 남은 본문(1B)보다 긴 패킷, connect 없이 보낸 데이터
        client.send(b"hello").await.unwrap();
        client
            .send(&[0, 0, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 9, b'x'])
            .await
            .unwrap();
        client.send(&data(0, b"early")).await.unwrap();

        // 버린 datagram은 이벤트를 내지 않으므로 첫 이벤트가 connect의 Connected다.
        handshake(&client, 1).await;
        expect_connected(&mut events_rx).await;
        client.send(&data(1, b"ok")).await.unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { payload, .. } if payload == "ok"
        ));

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_resends_accept_for_repeated_connect() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 5).await;
        expect_connected(&mut events_rx).await;

        // accept가 유실된 상황: 같은 conn_id의 connect에는 accept만 다시 보내고 새 연결로 보지 않는다.
        handshake(&client, 5).await;
        assert_no_event(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_resets_peer_on_new_conn_id() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 1).await;
        expect_connected(&mut events_rx).await;

        // msg_id 1은 0을 기다리며 붙잡힌다.
        let held = Msg {
            delivery: Delivery::ReliableOrdered,
            msg_id: 1,
            payload: Bytes::from_static(b"held"),
        };
        client
            .send(&encode(PacketHeader::new(0, u16::MAX, 0), &[held]))
            .await
            .unwrap();

        // 클라이언트가 다시 시작했다: 이전 연결을 끊고 수신 상태를 새로 만든다.
        handshake(&client, 2).await;
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected {
                reason: DisconnectReason::Replaced,
                ..
            }
        ));
        expect_connected(&mut events_rx).await;

        let first = Msg {
            delivery: Delivery::ReliableOrdered,
            msg_id: 0,
            payload: Bytes::from_static(b"first"),
        };
        client
            .send(&encode(PacketHeader::new(0, u16::MAX, 0), &[first]))
            .await
            .unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { payload, .. } if payload == "first"
        ));
        assert_no_event(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_disconnects_on_disconnect_packet_with_same_conn_id() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = client_socket(server_addr).await;
        let client_addr = client.local_addr().unwrap();
        handshake(&client, 3).await;
        expect_connected(&mut events_rx).await;

        // 이전 연결에서 늦게 온 disconnect는 무시한다.
        client.send(&Control::Disconnect.encode(99)).await.unwrap();
        assert_no_event(&mut events_rx).await;

        client.send(&Control::Disconnect.encode(3)).await.unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected { peer, reason: DisconnectReason::Remote } if peer == PeerId::Udp(client_addr)
        ));

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_retransmits_reliable_until_acked() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(20)).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 1).await;
        let tx = expect_connected(&mut events_rx).await;

        tx.send(Delivery::ReliableOrdered, Bytes::from_static(b"r"))
            .unwrap();
        let (first, first_msgs) = recv_msgs(&client, Duration::from_secs(1)).await.unwrap();
        assert_eq!(
            first_msgs,
            vec![Msg {
                delivery: Delivery::ReliableOrdered,
                msg_id: 0,
                payload: Bytes::from_static(b"r"),
            }]
        );

        // ack하지 않으면 RTO 뒤 같은 메시지를 새 seq로 다시 보낸다.
        let (again, again_msgs) = recv_msgs(&client, Duration::from_secs(1)).await.unwrap();
        assert_eq!(again_msgs, first_msgs);
        assert_ne!(again.seq, first.seq);

        // 재전송 패킷을 ack하면 더 보내지 않는다.
        client
            .send(&encode(PacketHeader::new(0, again.seq, 0), &[]))
            .await
            .unwrap();
        assert!(
            recv_msgs(&client, Duration::from_millis(400))
                .await
                .is_none()
        );

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_disconnects_peer_after_max_retries() {
        // timeout(10s)보다 재시도 한도(RTO 150ms × 20회)가 먼저 온다.
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(10), Duration::from_millis(20)).await;

        let client = client_socket(server_addr).await;
        let client_addr = client.local_addr().unwrap();
        handshake(&client, 1).await;
        let tx = expect_connected(&mut events_rx).await;

        tx.send(Delivery::ReliableOrdered, Bytes::from_static(b"r"))
            .unwrap();
        let event = tokio::time::timeout(Duration::from_secs(5), events_rx.recv())
            .await
            .expect("timed out waiting for Disconnected")
            .unwrap();
        assert!(matches!(
            event,
            Event::Disconnected { peer, reason: DisconnectReason::RetriesExceeded } if peer == PeerId::Udp(client_addr)
        ));

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    /// (delivery, msg_id, payload)를 패킷 하나씩 차례로 보내고, 앱에 올라온 Message payload를 모은다.
    /// 끝에 보낸 Unreliable "end"까지 받으면 앞의 패킷은 모두 처리된 것이다.
    async fn deliver(sends: &[(Delivery, u16, &'static str)]) -> Vec<Bytes> {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;
        let client = client_socket(server_addr).await;
        handshake(&client, 1).await;
        expect_connected(&mut events_rx).await;

        let end = (Delivery::Unreliable, 0, "end");
        for (seq, (delivery, msg_id, payload)) in sends.iter().chain([&end]).enumerate() {
            let msg = Msg {
                delivery: *delivery,
                msg_id: *msg_id,
                payload: Bytes::from_static(payload.as_bytes()),
            };
            let header = PacketHeader::new(seq as u16, u16::MAX, 0);
            client.send(&encode(header, &[msg])).await.unwrap();
        }

        let mut got = Vec::new();
        loop {
            match recv_event(&mut events_rx).await.unwrap() {
                Event::Message { payload, .. } if payload == "end" => break,
                Event::Message { payload, .. } => got.push(payload),
                _ => {}
            }
        }

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
        got
    }

    #[tokio::test]
    async fn serve_delivers_reliable_ordered_in_order_once() {
        let got = deliver(&[
            (Delivery::ReliableOrdered, 1, "b"), // 0을 기다린다
            (Delivery::ReliableOrdered, 0, "a"),
            (Delivery::ReliableOrdered, 0, "a"), // 재전송 중복
            (Delivery::ReliableOrdered, 2, "c"),
        ])
        .await;
        assert_eq!(got, ["a", "b", "c"]);
    }

    #[tokio::test]
    async fn serve_delivers_reliable_unordered_on_arrival_once() {
        let got = deliver(&[
            (Delivery::ReliableUnordered, 1, "y"), // 0을 기다리지 않는다
            (Delivery::ReliableUnordered, 1, "y"), // 재전송 중복
            (Delivery::ReliableUnordered, 0, "x"),
            (Delivery::ReliableOrdered, 0, "o"), // msg_id는 종류마다 따로 센다
        ])
        .await;
        assert_eq!(got, ["y", "x", "o"]);
    }

    #[tokio::test]
    async fn connect_exchanges_messages_and_ends_on_server_shutdown() {
        let (server_addr, mut server_events, server_shutdown, server_handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(20)).await;

        let client_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (client_events_tx, mut client_events) = mpsc::unbounded_channel();
        let client_handle = tokio::spawn(connect(
            client_sock,
            server_addr,
            client_events_tx,
            std::future::pending::<()>(),
            Duration::from_secs(5),
            Duration::from_millis(20),
        ));

        let client_tx = match recv_event(&mut client_events).await.unwrap() {
            Event::Connected { peer, tx } => {
                assert_eq!(peer, PeerId::Udp(server_addr));
                tx
            }
            _ => panic!("expected Event::Connected"),
        };
        let server_tx = expect_connected(&mut server_events).await;

        client_tx
            .send(Delivery::ReliableOrdered, Bytes::from_static(b"hi"))
            .unwrap();
        assert!(matches!(
            recv_event(&mut server_events).await.unwrap(),
            Event::Message { payload, .. } if payload == "hi"
        ));
        server_tx
            .send(Delivery::ReliableOrdered, Bytes::from_static(b"yo"))
            .unwrap();
        assert!(matches!(
            recv_event(&mut client_events).await.unwrap(),
            Event::Message { payload, .. } if payload == "yo"
        ));

        // 서버가 끝나면서 보낸 disconnect로 클라이언트는 timeout을 기다리지 않고 끝난다.
        let _ = server_shutdown.send(());
        server_handle.await.unwrap().unwrap();
        assert!(matches!(
            recv_event(&mut client_events).await.unwrap(),
            Event::Disconnected { peer, reason: DisconnectReason::Remote } if peer == PeerId::Udp(server_addr)
        ));
        tokio::time::timeout(Duration::from_secs(1), client_handle)
            .await
            .expect("connect did not end after disconnect")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn connect_times_out_without_accept() {
        let silent = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (events_tx, _events_rx) = mpsc::unbounded_channel();

        let err = connect(
            client_sock,
            silent.local_addr().unwrap(),
            events_tx,
            std::future::pending::<()>(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, Error::Timeout));
    }
}
