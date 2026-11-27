use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

mod reliable;

use crate::net::{Event, PeerId, PeerSender};
use bytes::{Bytes, BytesMut};
use reliable::{PacketHeader, RecvAckState, ReliableMsg};
use tokio::io;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

pub const MAX_PACKET_SIZE: usize = 1200;

struct Peer {
    last_seen: Instant,
    next_seq: u16,
    recv_ack: RecvAckState,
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
                        next_seq: 0,
                        recv_ack: RecvAckState::new(),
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

/// shutdown이 끝날 때까지 패킷을 받는다.
/// 받은 패킷의 메시지마다 Message를 넘긴다. 처음 보는 주소면 그 앞에 Connected를 보낸다.
/// 형식이 틀린 datagram은 버리고 peer로 받지 않는다.
/// timeout 동안 패킷이 없던 peer와, shutdown 때 남아 있던 peer에는 Disconnected를 보낸다.
pub async fn serve<F: Future>(
    socket: UdpSocket,
    events: mpsc::UnboundedSender<Event>,
    shutdown: F,
    timeout: Duration,
    tick_interval: Duration,
) -> io::Result<()> {
    tokio::pin!(shutdown);

    let mut table = PeerTable::new(timeout);
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<(SocketAddr, Bytes)>();
    let mut buf = [0u8; MAX_PACKET_SIZE];
    let mut interval = tokio::time::interval(tick_interval);

    loop {
        tokio::select! {
            res = socket.recv_from(&mut buf) => {
                let (len, addr) = res?;
                let decoded = PacketHeader::decode(&buf[..len])
                    .and_then(|(header, body)| Ok((header, ReliableMsg::decode_message(body)?)));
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
                table.peers.get_mut(&addr).expect("touch로 등록했다").recv_ack.on_recv(header.seq);
                for msg in msgs {
                    if let Err(e) = events.send(Event::Message { peer: PeerId::Udp(addr), payload: msg.payload }) {
                        eprintln!("[{addr}] Message error {e}");
                        return Ok(());
                    }
                }
            }
            Some((addr, payload)) = out_rx.recv() => {
                let Some(peer) = table.peers.get_mut(&addr) else {
                    continue;
                };
                let (ack, ack_bits) = peer.recv_ack.to_header_ack();
                let header = PacketHeader::new(peer.next_seq, ack, ack_bits);
                peer.next_seq = peer.next_seq.wrapping_add(1);
                // msg_id는 아직 아무도 읽지 않는다. 신뢰 계층을 붙일 때 발급한다.
                let msg = ReliableMsg { msg_id: 0, payload };
                let mut packet = BytesMut::new();
                ReliableMsg::encode_packet(&header, &[msg], &mut packet)
                    .expect("PeerSender::send가 MAX_MESSAGE_LEN을 확인했다");
                if let Err(e) = socket.send_to(&packet, addr).await {
                    eprintln!("[{addr}] send to error {e}");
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
            }
            _ = &mut shutdown => {
                // TCP처럼 남은 peer마다 Disconnected를 한 번씩 보낸다 (ADR 0002).
                for addr in table.peers.keys() {
                    let _ = events.send(Event::Disconnected { peer: PeerId::Udp(*addr) });
                }
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Delivery;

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

    /// 테스트 클라이언트가 보내는 메시지 하나짜리 패킷. 서버에게 받은 패킷이 없다고 ack한다.
    fn packet(seq: u16, payload: &'static [u8]) -> BytesMut {
        let msg = ReliableMsg {
            msg_id: 0,
            payload: Bytes::from_static(payload),
        };
        let mut buf = BytesMut::new();
        ReliableMsg::encode_packet(&PacketHeader::new(seq, u16::MAX, 0), &[msg], &mut buf).unwrap();
        buf
    }

    async fn recv_packet(sock: &UdpSocket) -> (PacketHeader, Vec<ReliableMsg>) {
        let mut buf = [0u8; MAX_PACKET_SIZE];
        let n = tokio::time::timeout(Duration::from_secs(1), sock.recv(&mut buf))
            .await
            .expect("timed out waiting for packet")
            .unwrap();
        let (header, body) = PacketHeader::decode(&buf[..n]).unwrap();
        (header, ReliableMsg::decode_message(body).unwrap())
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
        let (header, msgs) = recv_packet(&client).await;
        // 서버의 첫 패킷(seq 0)이 클라이언트의 seq 1과 그 앞의 seq 0을 ack한다.
        assert_eq!(header, PacketHeader::new(0, 1, 0b1));
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].payload, Bytes::from_static(b"reply"));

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
        let mut buf = [0u8; 64];
        let recv_res = tokio::time::timeout(Duration::from_millis(60), client.recv(&mut buf)).await;
        assert!(recv_res.is_err(), "expired peer must not receive packets");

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

        let (_, msgs1) = recv_packet(&client1).await;
        assert_eq!(msgs1[0].payload, Bytes::from_static(b"to-1"));

        let (_, msgs2) = recv_packet(&client2).await;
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
            .send(&[0, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 9, b'x'])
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
}
