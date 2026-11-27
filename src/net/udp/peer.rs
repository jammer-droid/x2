use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bytes::Bytes;

use super::ack::RecvAckState;
use super::packet::Msg;
use super::reliable::{MsgDeduplicator, OrderedRecvBuffer, ReliableConfig, ReliableSender};
use crate::error::Result;
use crate::net::{Delivery, DisconnectReason};

/// rnet u6-ordered에서 쓰던 값
const RELIABLE: ReliableConfig = ReliableConfig {
    initial_rto: Duration::from_millis(150),
    min_rto: Duration::from_millis(50),
    max_rto: Duration::from_secs(1),
    max_retries: 20,
};

pub struct Peer {
    pub conn_id: u32,
    last_seen: Instant,
    pub recv_ack: RecvAckState,
    pub sender: ReliableSender,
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
    pub fn poll(&mut self, now: Instant, need_ack: bool) -> Result<Vec<Bytes>, DisconnectReason> {
        let (ack, ack_bits) = self.recv_ack.to_header_ack();
        let mut packets = self.sender.poll_packets(now, ack, ack_bits)?;
        if packets.is_empty() && need_ack {
            packets.push(self.sender.build_ack_only(ack, ack_bits));
        }
        Ok(packets)
    }

    /// 받은 메시지 중 앱에 올릴 payload를 순서대로 돌려준다.
    /// ReliableOrdered는 빠진 번호가 채워질 때까지 붙잡고, ReliableUnordered는 중복만 거른다.
    pub fn receive(&mut self, msgs: Vec<Msg>) -> Vec<Bytes> {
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

pub struct PeerTable {
    pub peers: HashMap<SocketAddr, Peer>,
    timeout: Duration,
}

impl PeerTable {
    pub fn new(timeout: Duration) -> Self {
        Self {
            peers: HashMap::new(),
            timeout,
        }
    }

    /// 새 연결을 등록한다. 같은 주소에 있던 연결 상태는 버린다.
    pub fn insert(&mut self, addr: SocketAddr, conn_id: u32, now: Instant) {
        self.peers.insert(addr, Peer::new(conn_id, now));
    }

    /// 연결된 주소면 last_seen을 갱신하고 peer를 돌려준다.
    pub fn touch(&mut self, addr: SocketAddr, now: Instant) -> Option<&mut Peer> {
        let peer = self.peers.get_mut(&addr)?;
        peer.last_seen = now;
        Some(peer)
    }

    pub fn remove_expired(&mut self, now: Instant) -> Vec<SocketAddr> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
