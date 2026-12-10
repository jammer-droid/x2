use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};

use super::ack::{RecvAckState, SendAckState};
use super::channel::{self, Chan};
use super::fragment::FragmentLink;
use super::large::LargeLink;
use super::packet::{Fragment, Msg, MsgChannel, PacketHeader, Slice, SliceBits};
use crate::error::Result;
use crate::net::{Channel, DisconnectReason, joined};
use metrics::{Counter, counter};
use tracing::debug_span;

// rnet u6-ordered에서 쓰던 값
const INITIAL_RTO: Duration = Duration::from_millis(150);
const MIN_RTO: Duration = Duration::from_millis(50);
const MAX_RTO: Duration = Duration::from_secs(1);
// 재전송 간격을 두 배씩 늘려 loopback(RTO 50ms)에서 약 10.6초에 끊긴다. Timeout(10초)에 맞춘 값이다.
pub(super) const MAX_RETRIES: u32 = 13;

/// serve나 connect 하나의 counter. 시작할 때 한 번 만들고 연결마다 핸들을 복제해 나눠 준다.
pub struct LinkCounters {
    ordered: Counter,
    unordered: Counter,
    large: Counter,
    data_packets: Counter,
    data_bytes: Counter,
}

impl LinkCounters {
    pub fn new(peer_kind: &'static str) -> Self {
        let counter = |channel: Channel| counter!("retransmits_total", "link" => peer_kind, "channel" => channel.as_str());
        Self {
            ordered: counter(Channel::Ordered),
            unordered: counter(Channel::Unordered),
            large: counter(Channel::Large),
            // 메시지를 실은 Data 패킷과 그 바이트. ack만 담은 패킷은 세지 않아, 둘로 패킷이 얼마나 차는지 본다.
            data_packets: counter!("data_packets_sent_total", "link" => peer_kind),
            data_bytes: counter!("data_packet_bytes_sent_total", "link" => peer_kind),
        }
    }
}

pub struct Peer {
    addr: SocketAddr,
    pub token: u64,
    last_seen: Instant,
    data: DataLink,
    large: LargeLink,
    fragment: FragmentLink,
    /// 마지막 poll 뒤 Data 채널이나 Fragment에 새 메시지가 들어왔다.
    unflushed: bool,
}

impl Peer {
    pub fn new(addr: SocketAddr, token: u64, now: Instant, counters: &LinkCounters) -> Self {
        Self {
            addr,
            token,
            last_seen: now,
            data: DataLink::new(counters),
            large: LargeLink::new(counters.large.clone()),
            fragment: FragmentLink::new(),
            unflushed: false,
        }
    }

    pub fn touch(&mut self, now: Instant) {
        self.last_seen = now;
    }

    pub fn is_expired(&self, now: Instant, timeout: Duration) -> bool {
        now.duration_since(self.last_seen) >= timeout
    }

    /// 앱의 flush는 이때만 poll한다. 그 밖의 ack, heartbeat, 재전송은 Data tick이 맡는다.
    pub fn has_unflushed(&self) -> bool {
        self.unflushed
    }

    // 앱 채널을 더하면 여기서 컴파일이 멈춘다. 어느 Link로 갈지 정하라는 뜻이다.
    pub fn send(&mut self, channel: Channel, head: Bytes, payload: Bytes) {
        // Large는 LARGE_TICK에만 나가므로 flush가 보낼 새 메시지로 치지 않는다.
        self.unflushed |= channel != Channel::Large;
        match channel {
            Channel::Ordered => self.data.enqueue(MsgChannel::Ordered, head, payload),
            Channel::Unordered => self.data.enqueue(MsgChannel::Unordered, head, payload),
            Channel::Unreliable => self.data.enqueue(MsgChannel::Unreliable, head, payload),
            Channel::Large => self.large.enqueue(joined(head, payload)),
            Channel::Fragment => self.fragment.enqueue(joined(head, payload)),
        }
    }

    pub fn receive(
        &mut self,
        header: &PacketHeader,
        msgs: impl Iterator<Item = Msg>,
        now: Instant,
        out: &mut Vec<(Channel, Bytes)>,
        buf: &mut BytesMut,
        packets: &mut Vec<Bytes>,
    ) {
        self.data.receive(header, msgs, now, out, buf, packets);
    }

    pub fn receive_slice(&mut self, slice: &Slice, payloads: &mut Vec<(Channel, Bytes)>) {
        self.large.receive_slice(slice, payloads);
    }

    pub fn on_slice_ack(&mut self, chunk_id: u16, received: SliceBits) {
        self.large.on_slice_ack(chunk_id, received);
    }

    pub fn receive_fragment(&mut self, frag: &Fragment, payloads: &mut Vec<(Channel, Bytes)>) {
        self.fragment.receive(frag, payloads);
    }

    /// Data tick과 앱의 flush에서 부른다. Data 패킷 뒤에 Fragment 조각을 보낸다.
    pub fn poll(
        &mut self,
        now: Instant,
        buf: &mut BytesMut,
        msgs: &mut Vec<Msg>,
        out: &mut Vec<Bytes>,
    ) -> Result<(), DisconnectReason> {
        let _span = debug_span!("udp", peer = %self.addr).entered();
        self.unflushed = false;
        self.data.poll(now, self.token, buf, msgs, out)?;
        self.fragment.poll(self.token, buf, out);
        Ok(())
    }

    /// Large tick(LARGE_TICK)에서만 부른다. 슬라이스와 SLICE_ACK을 tick 예산만큼만 보낸다.
    /// 보내던 Large 메시지를 상대가 모두 받았으면 true다.
    pub fn poll_large(&mut self, now: Instant, buf: &mut BytesMut, out: &mut Vec<Bytes>) -> bool {
        self.large.poll(now, self.token, buf, out)
    }
}

/// Data 패킷 파이프라인: seq/ack와 메시지 채널.
struct DataLink {
    recv_ack: RecvAckState,
    send_ack: SendAckState,
    channels: [Chan; channel::COUNT],
    sent_packets: Counter,
    sent_bytes: Counter,
}

impl DataLink {
    fn new(counters: &LinkCounters) -> Self {
        Self {
            recv_ack: RecvAckState::new(),
            send_ack: SendAckState::new(INITIAL_RTO, MIN_RTO, MAX_RTO),
            channels: channel::new_all(counters.ordered.clone(), counters.unordered.clone()),
            sent_packets: counters.data_packets.clone(),
            sent_bytes: counters.data_bytes.clone(),
        }
    }

    fn enqueue(&mut self, channel: MsgChannel, head: Bytes, payload: Bytes) {
        self.channels[channel as usize].enqueue(head, payload);
    }

    /// 받은 패킷을 처리하고, 앱에 올릴 payload를 받은 채널과 함께 out에 순서대로 넣는다.
    /// Ordered는 빠진 번호가 채워질 때까지 붙잡고, Unordered는 중복만 거른다.
    fn receive(
        &mut self,
        header: &PacketHeader,
        msgs: impl Iterator<Item = Msg>,
        now: Instant,
        out: &mut Vec<(Channel, Bytes)>,
        buf: &mut BytesMut,
        packets: &mut Vec<Bytes>,
    ) {
        let send_ack = &mut self.send_ack;
        self.recv_ack.receive(header.seq, |(ack, ack_bits)| {
            packets.push(send_ack.build_ack_only(header.token, ack, ack_bits, buf))
        });

        // ack된 패킷에 실렸던 메시지를 그 채널에 알린다.
        let channels = &mut self.channels;
        self.send_ack
            .on_ack(header.ack, header.ack_bits, now, |(channel, msg_id)| {
                channels[channel as usize].on_ack(msg_id)
            });

        for msg in msgs {
            let channel = match msg.channel {
                MsgChannel::Ordered => Channel::Ordered,
                MsgChannel::Unordered => Channel::Unordered,
                MsgChannel::Unreliable => Channel::Unreliable,
            };
            self.channels[msg.channel as usize]
                .receive(msg.msg_id, msg.payload, |p| out.push((channel, p)));
        }
    }

    /// 새 메시지와 RTO가 지난 메시지를 buf에 패킷으로 쓰고 out에 넣는다.
    /// 보낼 메시지가 없으면 ack만 담은 패킷(heartbeat)을 하나 만든다.
    /// msgs는 채널이 내놓은 메시지를 담는 작업 공간이다. 호출하는 쪽이 peer들 사이에서 같이 쓴다.
    fn poll(
        &mut self,
        now: Instant,
        token: u64,
        buf: &mut BytesMut,
        msgs: &mut Vec<Msg>,
        out: &mut Vec<Bytes>,
    ) -> Result<(), DisconnectReason> {
        let (ack, ack_bits) = self.recv_ack.take_header_ack();

        // 각 채널의 pending 목록에서 전송할 메시지를 가져오고,
        // 앞선 poll이 RetriesExceeded로 중간에 끝났으면 다른 peer의 메시지가 남아 있을 수 있어 먼저 비운다.
        msgs.clear();
        let rto = self.send_ack.rto();
        for channel in &mut self.channels {
            channel.take_sendable(now, rto, MAX_RTO, MAX_RETRIES, msgs)?;
        }
        // 메시지를 패킷으로 묶는다.
        // out에 다른 Link의 패킷이 먼저 들어 있을 수 있어, 이번에 넣은 Data 패킷 수만 센다.
        let before = out.len();
        self.send_ack
            .send(msgs, now, token, ack, ack_bits, buf, out);

        let sent = &out[before..];
        self.sent_packets.increment(sent.len() as u64);
        self.sent_bytes
            .increment(sent.iter().map(|packet| packet.len() as u64).sum());
        let channels = &self.channels;
        // 이미 ack를 받은 메시지는 forget
        self.send_ack
            .forget(|(channel, msg_id)| channels[channel as usize].is_pending(msg_id));

        // DataLink에서 전송하는 데이터가 없으면 ack 패킷만 만들어 추가
        if out.len() == before {
            out.push(self.send_ack.build_ack_only(token, ack, ack_bits, buf));
        }
        Ok(())
    }
}

pub struct PeerTable {
    pub peers: HashMap<SocketAddr, Peer>,
    timeout: Duration,
    counters: LinkCounters,
}

impl PeerTable {
    pub fn new(timeout: Duration, counters: LinkCounters) -> Self {
        Self {
            peers: HashMap::new(),
            timeout,
            counters,
        }
    }

    /// 새 연결을 등록한다. 같은 주소에 있던 연결 상태는 버린다.
    pub fn insert(&mut self, addr: SocketAddr, token: u64, now: Instant) {
        self.peers
            .insert(addr, Peer::new(addr, token, now, &self.counters));
    }

    /// 연결된 주소이고 token이 그 연결의 것이면 last_seen을 갱신하고 peer를 돌려준다.
    pub fn touch(&mut self, addr: SocketAddr, token: u64, now: Instant) -> Option<&mut Peer> {
        let peer = self
            .peers
            .get_mut(&addr)
            .filter(|peer| peer.token == token)?;
        peer.touch(now);
        Some(peer)
    }

    /// 만료된 peer를 지우고 그 주소와 token을 돌려준다.
    pub fn remove_expired(&mut self, now: Instant) -> Vec<(SocketAddr, u64)> {
        let expired: Vec<(SocketAddr, u64)> = self
            .peers
            .iter()
            .filter_map(|(addr, peer)| {
                peer.is_expired(now, self.timeout)
                    .then_some((*addr, peer.token))
            })
            .collect();

        for (addr, _) in &expired {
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
        let mut table = PeerTable::new(Duration::from_millis(200), LinkCounters::new("test"));
        let t0 = Instant::now();

        table.insert(addr1, 1, t0);
        assert!(table.touch(addr1, 1, t0).is_some());
        assert!(table.touch(addr2, 1, t0).is_none());

        // 같은 주소라도 token이 다르면(이전 연결의 패킷) last_seen을 갱신하지 않는다.
        let t100 = t0 + Duration::from_millis(100);
        assert!(table.touch(addr1, 2, t100).is_none());
        assert_eq!(
            table.remove_expired(t0 + Duration::from_millis(200)),
            vec![(addr1, 1)]
        );
    }

    #[test]
    fn test_expired_boundary() {
        let addr1 = addr(10001);
        let mut table = PeerTable::new(Duration::from_millis(200), LinkCounters::new("test")); // expired at 200
        let t0 = Instant::now();
        table.insert(addr1, 1, t0); // t = 0

        let res = table.remove_expired(t0 + Duration::from_millis(199)); // t = 199
        assert!(res.is_empty());

        let t200 = t0 + Duration::from_millis(200); // t = 200
        let res = table.remove_expired(t200);
        assert_eq!(res, vec![(addr1, 1)]);
        assert!(table.peers.is_empty());
        assert!(table.remove_expired(t200).is_empty());
    }

    #[test]
    fn test_partial_peer_touch() {
        let mut table = PeerTable::new(Duration::from_millis(200), LinkCounters::new("test"));
        let addr1 = addr(10001);
        let addr2 = addr(10002);
        let t0 = Instant::now();

        table.insert(addr1, 1, t0);
        table.insert(addr2, 2, t0);

        let t101 = t0 + Duration::from_millis(101); // t = 101
        assert!(table.remove_expired(t101).is_empty());

        assert!(table.touch(addr1, 1, t101).is_some()); // renew addr1 at t = 101

        let t201 = t0 + Duration::from_millis(201); // t = 201
        let expired = table.remove_expired(t201);
        assert_eq!(expired, vec![(addr2, 2)]);
        assert!(table.peers.len() == 1 && table.peers.contains_key(&addr1));

        let t301 = t0 + Duration::from_millis(301); // t = 301
        let expired = table.remove_expired(t301);
        assert_eq!(expired, vec![(addr1, 1)]);
        assert!(table.peers.is_empty());
    }

    #[test]
    fn test_multiple_peers_expire_together() {
        let mut table = PeerTable::new(Duration::from_millis(200), LinkCounters::new("test"));
        let addr1 = addr(10001);
        let addr2 = addr(10002);
        let t0 = Instant::now();

        table.insert(addr1, 1, t0);
        table.insert(addr2, 2, t0);

        let expired = table.remove_expired(t0 + Duration::from_millis(200));
        assert_eq!(expired.len(), 2);
        assert!(expired.contains(&(addr1, 1)));
        assert!(expired.contains(&(addr2, 2)));
        assert!(table.peers.is_empty());
    }

    #[test]
    fn test_touch_after_expire_needs_new_connect() {
        let mut table = PeerTable::new(Duration::from_millis(200), LinkCounters::new("test"));
        let addr1 = addr(10001);
        let t0 = Instant::now();

        table.insert(addr1, 1, t0);

        let expired = table.remove_expired(t0 + Duration::from_millis(200)); // t = 200
        assert_eq!(expired, vec![(addr1, 1)]);
        assert!(
            table
                .touch(addr1, 1, t0 + Duration::from_millis(400))
                .is_none()
        );
    }
}
