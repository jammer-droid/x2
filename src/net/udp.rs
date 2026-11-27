use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

mod reliable;

use crate::net::{Delivery, Event, PeerId, PeerSender};
use bytes::Bytes;
use reliable::{
    MaxRetriesExceeded, Msg, MsgDeduplicator, OrderedRecvBuffer, PacketHeader, RecvAckState,
    ReliableConfig, ReliableSender,
};
use tokio::io;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

pub const MAX_PACKET_SIZE: usize = 1200;

/// rnet u6-ordered에서 쓰던 값
const RELIABLE: ReliableConfig = ReliableConfig {
    initial_rto: Duration::from_millis(150),
    min_rto: Duration::from_millis(50),
    max_rto: Duration::from_secs(1),
    max_retries: 20,
};

struct Peer {
    last_seen: Instant,
    recv_ack: RecvAckState,
    sender: ReliableSender,
    ordered: OrderedRecvBuffer,
    dedup: MsgDeduplicator,
}

impl Peer {
    /// 새 메시지와 RTO가 지난 메시지를 패킷으로 만든다.
    /// 보낼 메시지가 없고 need_ack이면 ack만 담은 패킷을 하나 만든다.
    fn poll(&mut self, now: Instant, need_ack: bool) -> Result<Vec<Bytes>, MaxRetriesExceeded> {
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

    /// 처음 보는 주소면 등록하고 true, 이미 있으면 last_seen만 갱신하고 false.
    fn touch(&mut self, addr: SocketAddr, now: Instant) -> bool {
        match self.peers.get_mut(&addr) {
            Some(peer) => {
                peer.last_seen = now; // 갱신
                false
            }
            None => {
                self.peers.insert(
                    addr,
                    Peer {
                        last_seen: now,
                        recv_ack: RecvAckState::new(),
                        sender: ReliableSender::new(&RELIABLE),
                        ordered: OrderedRecvBuffer::default(),
                        dedup: MsgDeduplicator::default(),
                    },
                );
                true
            }
        }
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

async fn send_packets(socket: &UdpSocket, addr: SocketAddr, packets: Vec<Bytes>) {
    for packet in packets {
        if let Err(e) = socket.send_to(&packet, addr).await {
            eprintln!("[{addr}] send to error {e}");
        }
    }
}

/// shutdown이 끝날 때까지 패킷을 받는다.
/// 받은 패킷의 메시지마다 Message를 넘긴다. 처음 보는 주소면 그 앞에 Connected를 보낸다.
/// 형식이 틀린 datagram은 버리고 peer로 받지 않는다.
/// 신뢰 메시지는 ack가 올 때까지 tick마다 RTO를 확인해 다시 보낸다.
/// tick마다 보낼 것이 없는 peer에는 ack만 담은 패킷을 보내 heartbeat를 겸한다.
/// timeout 동안 패킷이 없던 peer, 재시도 한도를 넘긴 peer, shutdown 때 남아 있던 peer에는 Disconnected를 보낸다.
pub async fn serve<F: Future>(
    socket: UdpSocket,
    events: mpsc::UnboundedSender<Event>,
    shutdown: F,
    timeout: Duration,
    tick_interval: Duration,
) -> io::Result<()> {
    tokio::pin!(shutdown);

    let mut table = PeerTable::new(timeout);
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<(SocketAddr, Delivery, Bytes)>();
    let mut buf = [0u8; MAX_PACKET_SIZE];
    let mut interval = tokio::time::interval(tick_interval);
    let mut failed: Vec<SocketAddr> = Vec::new();

    loop {
        tokio::select! {
            res = socket.recv_from(&mut buf) => {
                let (len, addr) = res?;
                let decoded = PacketHeader::decode(&buf[..len])
                    .and_then(|(header, body)| Ok((header, Msg::decode_message(body)?)));
                let (header, msgs) = match decoded {
                    Ok(packet) => packet,
                    Err(e) => {
                        eprintln!("[{addr}] bad packet {e}");
                        continue;
                    }
                };
                let now = Instant::now();
                if table.touch(addr, now) {
                    let tx = PeerSender::udp(addr, out_tx.clone());
                    if let Err(e) = events.send(Event::Connected { peer: PeerId::Udp(addr), tx }) {
                        eprintln!("[{addr}] Connected error {e}");
                        return Ok(());
                    }
                }
                let peer = table.peers.get_mut(&addr).expect("touch로 등록했다");
                peer.recv_ack.on_recv(header.seq);
                peer.sender.on_ack(header.ack, header.ack_bits, now);
                // 메시지가 든 패킷은 바로 ack한다. ack만 든 패킷에도 ack하면 양쪽이 끝없이 주고받는다.
                match peer.poll(now, !msgs.is_empty()) {
                    Ok(packets) => send_packets(&socket, addr, packets).await,
                    Err(MaxRetriesExceeded) => failed.push(addr),
                }
                for payload in peer.receive(msgs) {
                    if let Err(e) = events.send(Event::Message { peer: PeerId::Udp(addr), payload }) {
                        eprintln!("[{addr}] Message error {e}");
                        return Ok(());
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
                    Err(MaxRetriesExceeded) => failed.push(addr),
                }
            }
            _ = interval.tick() => {
                let now = Instant::now();
                for addr in table.remove_expired(now) {
                    if let Err(e) = events.send(Event::Disconnected { peer: PeerId::Udp(addr) }) {
                        eprintln!("[{addr}] Disconnected error {e}");
                        return Ok(());
                    }
                }
                for (addr, peer) in &mut table.peers {
                    match peer.poll(now, true) {
                        Ok(packets) => send_packets(&socket, *addr, packets).await,
                        Err(MaxRetriesExceeded) => failed.push(*addr),
                    }
                }
            }
            _ = &mut shutdown => {
                // TCP처럼 남은 peer마다 Disconnected를 한 번씩 보낸다 (ADR 0002).
                for addr in table.peers.keys() {
                    let _ = events.send(Event::Disconnected { peer: PeerId::Udp(*addr) });
                }
                return Ok(());
            }
        }
        for addr in failed.drain(..) {
            table.peers.remove(&addr);
            if let Err(e) = events.send(Event::Disconnected {
                peer: PeerId::Udp(addr),
            }) {
                eprintln!("[{addr}] Disconnected error {e}");
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    #[test]
    fn test_touch_first_and_retouch() {
        let addr1 = addr(10001);
        let addr2 = addr(10002);
        let mut table = PeerTable::new(Duration::from_secs(5));
        let t0 = Instant::now();

        assert!(table.touch(addr1, t0));
        assert!(!table.touch(addr1, t0));
        assert!(table.touch(addr2, t0));
    }

    #[test]
    fn test_expired_boundary() {
        let addr1 = addr(10001);
        let mut table = PeerTable::new(Duration::from_millis(200)); // expired at 200
        let t0 = Instant::now();
        assert!(table.touch(addr1, t0)); // t = 0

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

        assert!(table.touch(addr1, t0));
        assert!(table.touch(addr2, t0));

        let t101 = t0 + Duration::from_millis(101); // t = 101
        assert!(table.remove_expired(t101).is_empty());

        assert!(!table.touch(addr1, t101)); // renew addr1 at t = 101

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

        assert!(table.touch(addr1, t0));
        assert!(table.touch(addr2, t0));

        let expired = table.remove_expired(t0 + Duration::from_millis(200));
        assert_eq!(expired.len(), 2);
        assert!(expired.contains(&addr1));
        assert!(expired.contains(&addr2));
        assert!(table.peers.is_empty());
    }

    #[test]
    fn test_connect_after_expire() {
        let mut table = PeerTable::new(Duration::from_millis(200));
        let addr1 = addr(10001);
        let t0 = Instant::now();

        assert!(table.touch(addr1, t0));

        let expired = table.remove_expired(t0 + Duration::from_millis(200)); // t = 200
        assert_eq!(expired, vec![addr1]);
        assert!(table.peers.is_empty());

        assert!(table.touch(addr1, t0 + Duration::from_millis(400))); // new touch at t = 400
    }

    async fn spawn_serve(
        timeout: Duration,
        tick_interval: Duration,
    ) -> (
        SocketAddr,
        mpsc::UnboundedReceiver<Event>,
        tokio::sync::oneshot::Sender<()>,
        tokio::task::JoinHandle<io::Result<()>>,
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

    fn encode(header: PacketHeader, msgs: &[Msg]) -> BytesMut {
        let mut buf = BytesMut::new();
        Msg::encode_packet(&header, msgs, &mut buf).unwrap();
        buf
    }

    /// 테스트 클라이언트가 보내는 Unreliable 메시지 하나짜리 패킷. 서버에게 받은 패킷이 없다고 ack한다.
    fn packet(seq: u16, payload: &'static [u8]) -> BytesMut {
        encode(
            PacketHeader::new(seq, u16::MAX, 0),
            &[Msg {
                delivery: Delivery::Unreliable,
                msg_id: 0,
                payload: Bytes::from_static(payload),
            }],
        )
    }

    /// wait 안에 메시지가 든 패킷이 오면 돌려준다. ack만 든 패킷(즉시 ack, heartbeat)은 건너뛴다.
    async fn recv_msgs(sock: &UdpSocket, wait: Duration) -> Option<(PacketHeader, Vec<Msg>)> {
        let mut buf = [0u8; MAX_PACKET_SIZE];
        tokio::time::timeout(wait, async {
            loop {
                let n = sock.recv(&mut buf).await.unwrap();
                let (header, body) = PacketHeader::decode(&buf[..n]).unwrap();
                let msgs = Msg::decode_message(body).unwrap();
                if !msgs.is_empty() {
                    return (header, msgs);
                }
            }
        })
        .await
        .ok()
    }

    #[tokio::test]
    async fn serve_connect_message_and_reply() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_addr = client.local_addr().unwrap();
        client.connect(server_addr).await.unwrap();

        client.send(&packet(0, b"hello")).await.unwrap();

        let tx = match recv_event(&mut events_rx).await.unwrap() {
            Event::Connected { peer, tx } => {
                assert_eq!(peer, PeerId::Udp(client_addr));
                tx
            }
            _ => panic!("expected Event::Connected"),
        };

        match recv_event(&mut events_rx).await.unwrap() {
            Event::Message { peer, payload } => {
                assert_eq!(peer, PeerId::Udp(client_addr));
                assert_eq!(payload, Bytes::from_static(b"hello"));
            }
            _ => panic!("expected Event::Message"),
        }

        // 메시지가 든 패킷은 바로 ack한다. 서버의 첫 패킷(seq 0)이 클라이언트 seq 0을 ack한다.
        let mut buf = [0u8; MAX_PACKET_SIZE];
        let n = tokio::time::timeout(Duration::from_secs(1), client.recv(&mut buf))
            .await
            .expect("timed out waiting for ack")
            .unwrap();
        let (header, body) = PacketHeader::decode(&buf[..n]).unwrap();
        assert_eq!(header, PacketHeader::new(0, 0, 0));
        assert!(body.is_empty());

        // 두 번째 패킷에서는 Connected 없이 Message만 와야 한다.
        client.send(&packet(1, b"world")).await.unwrap();
        match recv_event(&mut events_rx).await.unwrap() {
            Event::Message { peer, payload } => {
                assert_eq!(peer, PeerId::Udp(client_addr));
                assert_eq!(payload, Bytes::from_static(b"world"));
            }
            _ => panic!("expected Event::Message"),
        }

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

        // shutdown 시 남은 peer에 Disconnected를 보내고 종료한다.
        // events sender가 drop되어 그 뒤 recv()는 None을 반환한다.
        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected { peer } if peer == PeerId::Udp(client_addr)
        ));
        assert!(recv_event(&mut events_rx).await.is_none());
    }

    #[tokio::test]
    async fn serve_peer_timeout_and_ignore_send_after_expire() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_millis(80), Duration::from_millis(20)).await;

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_addr = client.local_addr().unwrap();
        client.connect(server_addr).await.unwrap();

        client.send(&packet(0, b"ping")).await.unwrap();

        let tx = match recv_event(&mut events_rx).await.unwrap() {
            Event::Connected { peer, tx } => {
                assert_eq!(peer, PeerId::Udp(client_addr));
                tx
            }
            _ => panic!("expected Event::Connected"),
        };
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { peer, payload } if peer == PeerId::Udp(client_addr) && payload == Bytes::from_static(b"ping")
        ));

        // timeout 경과 후 Disconnected가 발행된다.
        match recv_event(&mut events_rx).await.unwrap() {
            Event::Disconnected { peer } => assert_eq!(peer, PeerId::Udp(client_addr)),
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

        // 만료 뒤 같은 주소로 다시 보내면 새 Connected + Message가 발행된다.
        client.send(&packet(1, b"back")).await.unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Connected { peer, .. } if peer == PeerId::Udp(client_addr)
        ));
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { peer, payload } if peer == PeerId::Udp(client_addr) && payload == Bytes::from_static(b"back")
        ));

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_multiple_peers_route_replies_independently() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client1 = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr1 = client1.local_addr().unwrap();
        client1.connect(server_addr).await.unwrap();

        let client2 = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr2 = client2.local_addr().unwrap();
        client2.connect(server_addr).await.unwrap();

        client1.send(&packet(0, b"from-1")).await.unwrap();
        let tx1 = match recv_event(&mut events_rx).await.unwrap() {
            Event::Connected { peer, tx } => {
                assert_eq!(peer, PeerId::Udp(addr1));
                tx
            }
            _ => panic!("expected Connected for client1"),
        };
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { peer, payload } if peer == PeerId::Udp(addr1) && payload == Bytes::from_static(b"from-1")
        ));

        client2.send(&packet(0, b"from-2")).await.unwrap();
        let tx2 = match recv_event(&mut events_rx).await.unwrap() {
            Event::Connected { peer, tx } => {
                assert_eq!(peer, PeerId::Udp(addr2));
                tx
            }
            _ => panic!("expected Connected for client2"),
        };
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { peer, payload } if peer == PeerId::Udp(addr2) && payload == Bytes::from_static(b"from-2")
        ));

        tx1.send(Delivery::Unreliable, Bytes::from_static(b"to-1"))
            .unwrap();
        tx2.send(Delivery::Unreliable, Bytes::from_static(b"to-2"))
            .unwrap();

        let (_, msgs1) = recv_msgs(&client1, Duration::from_secs(1)).await.unwrap();
        assert_eq!(msgs1[0].payload, Bytes::from_static(b"to-1"));

        let (_, msgs2) = recv_msgs(&client2, Duration::from_secs(1)).await.unwrap();
        assert_eq!(msgs2[0].payload, Bytes::from_static(b"to-2"));

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_exits_when_events_receiver_dropped() {
        let (server_addr, events_rx, _shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        drop(events_rx);

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client.connect(server_addr).await.unwrap();
        client.send(&packet(0, b"hello")).await.unwrap();

        let res = tokio::time::timeout(Duration::from_secs(1), handle)
            .await
            .expect("serve did not exit after events receiver dropped");
        res.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_drops_malformed_datagram_without_connecting() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client.connect(server_addr).await.unwrap();

        // 패킷 헤더보다 짧은 datagram, 메시지 len(9)이 남은 본문(1B)보다 긴 패킷
        client.send(b"hello").await.unwrap();
        client
            .send(&[0, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 9, b'x'])
            .await
            .unwrap();
        client.send(&packet(0, b"ok")).await.unwrap();

        // 버린 datagram은 이벤트를 내지 않으므로 첫 이벤트가 정상 패킷의 Connected다.
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Connected { .. }
        ));
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { payload, .. } if payload == Bytes::from_static(b"ok")
        ));

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_retransmits_reliable_until_acked() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(20)).await;

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client.connect(server_addr).await.unwrap();
        client.send(&packet(0, b"hi")).await.unwrap();

        let tx = match recv_event(&mut events_rx).await.unwrap() {
            Event::Connected { tx, .. } => tx,
            _ => panic!("expected Event::Connected"),
        };
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { .. }
        ));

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
            .send(&encode(PacketHeader::new(1, again.seq, 0), &[]))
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

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_addr = client.local_addr().unwrap();
        client.connect(server_addr).await.unwrap();
        client.send(&packet(0, b"hi")).await.unwrap();

        let tx = match recv_event(&mut events_rx).await.unwrap() {
            Event::Connected { tx, .. } => tx,
            _ => panic!("expected Event::Connected"),
        };
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { .. }
        ));

        tx.send(Delivery::ReliableOrdered, Bytes::from_static(b"r"))
            .unwrap();
        let event = tokio::time::timeout(Duration::from_secs(5), events_rx.recv())
            .await
            .expect("timed out waiting for Disconnected")
            .unwrap();
        assert!(matches!(
            event,
            Event::Disconnected { peer } if peer == PeerId::Udp(client_addr)
        ));

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    /// (delivery, msg_id, payload)를 패킷 하나씩 차례로 보내고, 앱에 올라온 Message payload를 모은다.
    /// 끝에 보낸 Unreliable "end"까지 받으면 앞의 패킷은 모두 처리된 것이다.
    async fn deliver(sends: &[(Delivery, u16, &'static str)]) -> Vec<Bytes> {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client.connect(server_addr).await.unwrap();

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
}
