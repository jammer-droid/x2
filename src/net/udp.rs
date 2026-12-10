use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

mod ack;
mod channel;
mod fragment;
mod large;
mod packet;
mod peer;
mod rcvbuf;

use crate::error::{Error, Result};
use crate::net::{Channel, DisconnectReason, Event, PeerId, PeerSender, batch};
use bytes::{Bytes, BytesMut};
use metrics::{Counter, counter, gauge};
use packet::{Control, MAX_MSGS_PER_PACKET, Packet};
use peer::{LinkCounters, Peer, PeerTable};
use rcvbuf::Rcvbuf;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;
use tracing::warn;

pub const MAX_PACKET_SIZE: usize = 1200;
/// 송수신 버퍼 덩어리. datagram과 패킷을 앞에서부터 길이만큼 잘라 쓰고,
/// 잘라 준 Bytes가 모두 drop되면 같은 메모리를 처음부터 다시 쓴다.
const CHUNK: usize = 64 * 1024;
/// disconnect를 연달아 보내는 횟수. 일부가 유실돼도 상대가 자기 timeout까지 기다리지 않게 한다.
/// 받는 쪽은 첫 disconnect에서 끊으므로 나머지는 token이 맞지 않아 버려진다.
const DISCONNECT_REPEAT: usize = 10;
/// sendmmsg 한 번에 넘기는 datagram 수 상한. 호출마다 주소와 헤더 배열을 스택에 이만큼 만든다.
#[cfg(target_os = "linux")]
const SENDMMSG_BATCH: usize = 64;
#[cfg(target_os = "linux")]
const RECVMMSG_BATCH: usize = 64;

/// 앱이 PeerSender로 net에 넘기는 것. 메시지와 flush가 한 채널로 와서 순서가 지켜진다.
pub(crate) enum Out {
    /// flush가 true면 메시지를 넣고 그 자리에서 flush한다(send_now). head는 비어 있지 않으면 payload 앞에 이어진다.
    Send {
        channel: Channel,
        head: Bytes,
        payload: Bytes,
        flush: bool,
    },
    /// 메시지 여러 개(send_many). 같은 묶음을 여러 peer에 넘길 때 peer마다 net 채널을 한 번만 거치고, 묶음은 peer들이 같이 쓴다.
    SendMany(Arc<[(Channel, Bytes)]>),
    Flush,
}

impl Out {
    /// 메시지를 peer에 넣고, 그 자리에서 flush할지 돌려준다.
    fn apply(self, peer: &mut Peer) -> bool {
        match self {
            Out::Send {
                channel,
                head,
                payload,
                flush,
            } => {
                peer.send(channel, head, payload);
                flush
            }
            Out::SendMany(msgs) => {
                for (channel, payload) in msgs.iter() {
                    peer.send(*channel, Bytes::new(), payload.clone());
                }
                false
            }
            Out::Flush => true,
        }
    }
}

/// UdpSocket과 그 지표.
/// counter는 datagram마다 macro로 찾지 않도록 serve나 connect를 시작할 때 한 번 만든다.
struct Socket {
    inner: UdpSocket,
    sent: Counter,
    received: Counter,
    disconnects: Disconnects,
    rcvbuf: Rcvbuf,
}

impl Socket {
    fn new(inner: UdpSocket, peer_kind: &'static str) -> Self {
        Self {
            inner,
            sent: counter!("datagrams_sent_total", "link" => peer_kind),
            received: counter!("datagrams_received_total", "link" => peer_kind),
            disconnects: Disconnects::new(peer_kind),
            rcvbuf: Rcvbuf::new(peer_kind),
        }
    }

    async fn recv(&self, buf: &mut BytesMut) -> std::io::Result<(usize, SocketAddr)> {
        let received = self.inner.recv_buf_from(buf).await?;
        self.received.increment(1);
        self.rcvbuf.received(&self.inner);
        Ok(received)
    }

    /// 송신 중 쌓인 datagram을 수신 차례마다 묶어서 꺼낸다. 500~550봇에서 초당 약 2.7만 개를
    /// 하나씩 읽을 때 4 MiB 수신 큐에서도 유실이 있어, Linux에서는 시스템 호출을 묶음당 한 번만 한다.
    #[cfg(target_os = "linux")]
    async fn recv_batch(
        &self,
        buf: &mut BytesMut,
        batch: &mut Vec<(SocketAddr, Bytes)>,
    ) -> std::io::Result<()> {
        use std::os::fd::AsRawFd;
        let fd = self.inner.as_raw_fd();
        let count = self
            .inner
            .async_io(tokio::io::Interest::READABLE, || recvmmsg(fd, buf, batch))
            .await?;
        self.received.increment(count as u64);
        self.rcvbuf.received(&self.inner);
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    async fn recv_batch(
        &self,
        buf: &mut BytesMut,
        batch: &mut Vec<(SocketAddr, Bytes)>,
    ) -> std::io::Result<()> {
        use bytes::BufMut;
        // 한 바이트 더 받아 슬롯을 꽉 채운 패킷과 잘린 패킷을 구별한다.
        buf.reserve(MAX_PACKET_SIZE + 1);
        let (len, addr) = self
            .inner
            .recv_buf_from(&mut buf.limit(MAX_PACKET_SIZE + 1))
            .await?;
        self.received.increment(1);
        self.rcvbuf.received(&self.inner);
        if len > MAX_PACKET_SIZE {
            warn!(peer = %addr, "oversized datagram");
            buf.clear();
        } else {
            batch.push((addr, buf.split_to(len).freeze()));
        }
        Ok(())
    }

    /// net tick마다 수신 버퍼의 지표를 낸다.
    fn tick_rcvbuf(&self) {
        self.rcvbuf.tick(&self.inner);
    }

    async fn send_to(&self, packet: &[u8], addr: SocketAddr) -> std::io::Result<()> {
        self.inner.send_to(packet, addr).await?;
        self.sent.increment(1);
        Ok(())
    }

    async fn send(&self, addr: SocketAddr, packets: impl IntoIterator<Item = Bytes>) {
        for packet in packets {
            if let Err(e) = self.send_to(&packet, addr).await {
                warn!(peer = %addr, error = %e, "send failed");
            }
        }
    }

    /// 여러 peer에 갈 (주소, 패킷)을 보내고 비운다. Linux에서는 sendmmsg 한 번에 SENDMMSG_BATCH개까지 보내,
    /// 시스템 호출의 고정 비용을 datagram마다가 아니라 묶음마다 낸다(X2-271).
    #[cfg(target_os = "linux")]
    async fn send_batch(&self, out: &mut Vec<(SocketAddr, Bytes)>) {
        use std::os::fd::AsRawFd;
        let fd = self.inner.as_raw_fd();
        let mut sent = 0;
        while sent < out.len() {
            let rest = &out[sent..];
            match self
                .inner
                .async_io(tokio::io::Interest::WRITABLE, || sendmmsg(fd, rest))
                .await
            {
                Ok(n) => {
                    self.sent.increment(n as u64);
                    sent += n;
                }
                // sendmmsg는 첫 datagram이 실패할 때만 오류를 낸다. 그 datagram만 건너뛰고 나머지를 보낸다.
                Err(e) => {
                    warn!(peer = %rest[0].0, error = %e, "send failed");
                    sent += 1;
                }
            }
        }
        out.clear();
    }

    #[cfg(not(target_os = "linux"))]
    async fn send_batch(&self, out: &mut Vec<(SocketAddr, Bytes)>) {
        for (addr, packet) in out.drain(..) {
            self.send(addr, [packet]).await;
        }
    }

    /// disconnect를 DISCONNECT_REPEAT번 연달아 보낸다. 받았는지 확인하지 않는다.
    async fn send_disconnect(&self, addr: SocketAddr, token: u64) {
        let packet = Control::Disconnect { token }.encode();
        self.send(addr, std::iter::repeat_n(packet, DISCONNECT_REPEAT))
            .await;
    }

    /// 앱에 Disconnected를 올리고 센다.
    fn disconnected(
        &self,
        events: &mpsc::UnboundedSender<Event>,
        addr: SocketAddr,
        reason: DisconnectReason,
    ) -> std::result::Result<(), mpsc::error::SendError<Event>> {
        self.disconnects.get(reason).increment(1);
        events.send(Event::Disconnected {
            peer: PeerId::Udp(addr),
            reason,
        })
    }
}

/// 이유별 끊김 counter. 이유마다 필드를 두고 빠짐없는 match로 꺼내, 이유를 더하면 컴파일러가 그 counter를 요구한다.
/// 시작할 때 모두 만든다. 첫 끊김에 처음 생긴 시계열은 1에서 시작해 Prometheus의 increase가 그 1을 보지 못한다.
struct Disconnects {
    remote: Counter,
    timeout: Counter,
    retries_exceeded: Counter,
    replaced: Counter,
    shutdown: Counter,
    error: Counter,
}

impl Disconnects {
    fn new(peer_kind: &'static str) -> Self {
        let counter = |reason: DisconnectReason| counter!("disconnects_total", "link" => peer_kind, "reason" => reason.as_str());
        Self {
            remote: counter(DisconnectReason::Remote),
            timeout: counter(DisconnectReason::Timeout),
            retries_exceeded: counter(DisconnectReason::RetriesExceeded),
            replaced: counter(DisconnectReason::Replaced),
            shutdown: counter(DisconnectReason::Shutdown),
            error: counter(DisconnectReason::Error),
        }
    }

    fn get(&self, reason: DisconnectReason) -> &Counter {
        match reason {
            DisconnectReason::Remote => &self.remote,
            DisconnectReason::Timeout => &self.timeout,
            DisconnectReason::RetriesExceeded => &self.retries_exceeded,
            DisconnectReason::Replaced => &self.replaced,
            DisconnectReason::Shutdown => &self.shutdown,
            DisconnectReason::Error => &self.error,
        }
    }
}

#[cfg(target_os = "linux")]
fn recvmmsg(
    fd: std::os::fd::RawFd,
    buf: &mut BytesMut,
    batch: &mut Vec<(SocketAddr, Bytes)>,
) -> std::io::Result<usize> {
    buf.reserve(RECVMMSG_BATCH * MAX_PACKET_SIZE);
    // SAFETY: 셋 다 모든 바이트가 0이어도 유효한 C 구조체다.
    let mut addrs: [libc::sockaddr_storage; RECVMMSG_BATCH] = unsafe { std::mem::zeroed() };
    let mut iovs: [libc::iovec; RECVMMSG_BATCH] = unsafe { std::mem::zeroed() };
    let mut msgs: [libc::mmsghdr; RECVMMSG_BATCH] = unsafe { std::mem::zeroed() };
    for (i, slot) in buf
        .spare_capacity_mut()
        .chunks_exact_mut(MAX_PACKET_SIZE)
        .take(RECVMMSG_BATCH)
        .enumerate()
    {
        iovs[i].iov_base = slot.as_mut_ptr().cast();
        iovs[i].iov_len = MAX_PACKET_SIZE;
        let hdr = &mut msgs[i].msg_hdr;
        hdr.msg_name = (&raw mut addrs[i]).cast();
        hdr.msg_namelen = size_of::<libc::sockaddr_storage>() as libc::socklen_t;
        hdr.msg_iov = &raw mut iovs[i];
        hdr.msg_iovlen = 1;
    }
    // SAFETY: 각 헤더가 가리키는 주소와 겹치지 않는 쓰기 슬롯은 호출이 끝날 때까지 유효하다.
    let count = unsafe {
        libc::recvmmsg(
            fd,
            msgs.as_mut_ptr(),
            RECVMMSG_BATCH as _,
            0,
            std::ptr::null_mut(),
        )
    };
    if count < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let count = count as usize;
    for (addr, msg) in addrs.iter().zip(&msgs).take(count) {
        let addr = read_sockaddr(addr);
        // split_off는 capacity를 기준으로 자르므로 커널이 채우지 않은 슬롯 뒷부분을 초기화할 필요가 없다.
        let tail = buf.split_off(MAX_PACKET_SIZE);
        let mut slot = std::mem::replace(buf, tail);
        if msg.msg_hdr.msg_flags & libc::MSG_TRUNC != 0 {
            warn!(peer = %addr, "oversized datagram");
            continue;
        }
        // SAFETY: 잘리지 않은 datagram이므로 슬롯의 처음 msg_len 바이트를 커널이 썼다.
        unsafe { slot.set_len(msg.msg_len as usize) };
        batch.push((addr, slot.freeze()));
    }
    Ok(count)
}

#[cfg(target_os = "linux")]
fn read_sockaddr(storage: &libc::sockaddr_storage) -> SocketAddr {
    let ptr = std::ptr::from_ref(storage);
    match storage.ss_family as i32 {
        libc::AF_INET => {
            // SAFETY: 커널이 AF_INET으로 채운 sockaddr_storage는 sockaddr_in의 크기와 정렬을 만족한다.
            let addr = unsafe { &*ptr.cast::<libc::sockaddr_in>() };
            SocketAddr::from((
                addr.sin_addr.s_addr.to_ne_bytes(),
                u16::from_be(addr.sin_port),
            ))
        }
        libc::AF_INET6 => {
            // SAFETY: 커널이 AF_INET6으로 채운 sockaddr_storage는 sockaddr_in6의 크기와 정렬을 만족한다.
            let addr = unsafe { &*ptr.cast::<libc::sockaddr_in6>() };
            std::net::SocketAddrV6::new(
                addr.sin6_addr.s6_addr.into(),
                u16::from_be(addr.sin6_port),
                addr.sin6_flowinfo,
                addr.sin6_scope_id,
            )
            .into()
        }
        _ => unreachable!("UDP socket has an IPv4 or IPv6 peer"),
    }
}

/// packets 앞에서부터 SENDMMSG_BATCH개까지를 sendmmsg 한 번으로 보내고, 보낸 수를 돌려준다.
#[cfg(target_os = "linux")]
fn sendmmsg(fd: std::os::fd::RawFd, packets: &[(SocketAddr, Bytes)]) -> std::io::Result<usize> {
    let n = packets.len().min(SENDMMSG_BATCH);
    // SAFETY: 셋 다 모든 바이트가 0이어도 유효한 C 구조체다.
    let mut addrs: [libc::sockaddr_storage; SENDMMSG_BATCH] = unsafe { std::mem::zeroed() };
    let mut iovs: [libc::iovec; SENDMMSG_BATCH] = unsafe { std::mem::zeroed() };
    let mut msgs: [libc::mmsghdr; SENDMMSG_BATCH] = unsafe { std::mem::zeroed() };
    for (i, (addr, packet)) in packets[..n].iter().enumerate() {
        let len = write_sockaddr(addr, &mut addrs[i]);
        // sendmmsg는 iov_base를 읽기만 한다.
        iovs[i] = libc::iovec {
            iov_base: packet.as_ptr() as *mut libc::c_void,
            iov_len: packet.len(),
        };
        let hdr = &mut msgs[i].msg_hdr;
        hdr.msg_name = (&raw mut addrs[i]).cast();
        hdr.msg_namelen = len;
        hdr.msg_iov = &raw mut iovs[i];
        hdr.msg_iovlen = 1;
    }
    // SAFETY: msgs[..n]가 가리키는 주소, iovec, 패킷은 이 호출이 끝날 때까지 살아 있다.
    let sent = unsafe { libc::sendmmsg(fd, msgs.as_mut_ptr(), n as libc::c_uint, 0) };
    if sent < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(sent as usize)
    }
}

/// addr를 C의 sockaddr로 storage에 쓰고 그 길이를 돌려준다.
#[cfg(target_os = "linux")]
fn write_sockaddr(addr: &SocketAddr, storage: &mut libc::sockaddr_storage) -> libc::socklen_t {
    let storage: *mut libc::sockaddr_storage = storage;
    match addr {
        SocketAddr::V4(a) => {
            let sin = libc::sockaddr_in {
                sin_family: libc::AF_INET as libc::sa_family_t,
                sin_port: a.port().to_be(),
                // octets는 네트워크 바이트 순서다. 메모리에 그 순서대로 둔다.
                sin_addr: libc::in_addr {
                    s_addr: u32::from_ne_bytes(a.ip().octets()),
                },
                sin_zero: [0; 8],
            };
            // SAFETY: sockaddr_storage는 모든 sockaddr를 담을 크기와 정렬을 가진다.
            unsafe { storage.cast::<libc::sockaddr_in>().write(sin) };
            size_of::<libc::sockaddr_in>() as libc::socklen_t
        }
        SocketAddr::V6(a) => {
            let sin6 = libc::sockaddr_in6 {
                sin6_family: libc::AF_INET6 as libc::sa_family_t,
                sin6_port: a.port().to_be(),
                sin6_flowinfo: a.flowinfo(),
                sin6_addr: libc::in6_addr {
                    s6_addr: a.ip().octets(),
                },
                sin6_scope_id: a.scope_id(),
            };
            // SAFETY: 위와 같다.
            unsafe { storage.cast::<libc::sockaddr_in6>().write(sin6) };
            size_of::<libc::sockaddr_in6>() as libc::socklen_t
        }
    }
}

/// epoch 하나의 길이. response는 지금 epoch나 바로 앞 epoch에 만든 challenge만 받으므로 challenge는 만든 뒤 5~10초 동안 쓸 수 있다.
const EPOCH_LEN: Duration = Duration::from_secs(5);

// challenge 패킷에 담을 server salt를 계산한다. epoch는 started 뒤 지난 EPOCH_LEN 수다.
fn server_salt(secret: &RandomState, epoch: u64, addr: SocketAddr, client_salt: u64) -> u64 {
    secret.hash_one((epoch, addr, client_salt))
}

// response에 실려 온 server_salt가 받을 수 있는 epoch로 만든 것인지 본다.
fn server_salt_matches(
    secret: &RandomState,
    epoch: u64,
    addr: SocketAddr,
    client_salt: u64,
    echoed: u64,
) -> bool {
    echoed == server_salt(secret, epoch, addr, client_salt)
        || epoch
            .checked_sub(1)
            .is_some_and(|prev| echoed == server_salt(secret, prev, addr, client_salt))
}

fn challenge_epoch(started: Instant, now: Instant) -> u64 {
    now.duration_since(started).as_secs() / EPOCH_LEN.as_secs()
}

/// 서버 프로세스(hub, gw, node)와 클라이언트가 UDP 소켓을 여는 곳. Unix에서는 수신 버퍼를 키운다(rcvbuf::enlarge).
pub async fn bind(addr: impl tokio::net::ToSocketAddrs) -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind(addr).await?;
    rcvbuf::enlarge(&socket)?;
    Ok(socket)
}

/// shutdown이 끝날 때까지 연결을 받고 연결된 peer와 패킷을 주고받는다.
/// request에는 challenge로만 답하고, server_salt가 맞는 response를 받으면 accept로 답하고 Connected를 보낸다.
/// 연결되지 않은 주소의 데이터와 형식이 틀린 datagram은 버린다.
///
/// 송신은 tick과 앱의 flush에서 한다. 앱이 send할 때는 상태만 바꾼다.
/// Data 패킷을 받을 때는 받은 기록이 ack 창 밖으로 밀리기 전에 ack만 담은 패킷을 보낸다 (ADR 0004).
/// flush는 마지막 송신 뒤 Data 채널이나 Fragment에 새 메시지가 들어온 peer에만 한다.
/// 새 메시지와 함께 RTO가 지난 신뢰 메시지, 받은 패킷의 ack를 바로 보내고, 새 메시지가 없으면 아무것도 보내지 않는다.
/// Data tick은 같은 일을 모든 peer에 하고, 보낼 메시지가 없는 peer에는 ack만 담은 패킷을 보내 heartbeat를 겸한다.
/// Large는 Data tick과 따로 도는 LARGE_TICK마다 보낸다.
/// disconnect를 받은 peer, timeout 동안 패킷이 없던 peer, 재시도 한도를 넘긴 peer,
/// shutdown 때 남아 있던 peer에는 Disconnected를 보낸다. disconnect를 받은 peer 말고는 그 peer에 disconnect도 보낸다.
/// peer_kind는 상대편 종류(node, gw, client, hub)이고 지표의 `link` 라벨 값이다.
/// max_peers는 peer 수 상한이다. 닿으면 새 주소의 response를 버리고 센다. 같은 주소의 교체와 accept 재전송은 peer 수를 늘리지 않아 받는다.
pub async fn serve<F: Future>(
    socket: UdpSocket,
    peer_kind: &'static str,
    events: mpsc::UnboundedSender<Event>,
    shutdown: F,
    timeout: Duration,
    tick_interval: Duration,
    max_peers: Option<usize>,
) -> Result<()> {
    tokio::pin!(shutdown);

    let socket = Socket::new(socket, peer_kind);
    let secret = RandomState::new(); // server secret key
    let started = Instant::now(); // challenge epoch의 기준
    let mut table = PeerTable::new(timeout, LinkCounters::new(peer_kind));
    // 상한에 막혀 버린 response. 첫 거절에 시계열이 생기면 increase가 그 1을 보지 못하므로 시작할 때 만든다.
    let refused = counter!("responses_refused_total", "link" => peer_kind);
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<(SocketAddr, u64, Out)>();
    // 앱이 넘겼지만 serve가 아직 꺼내지 못한 송신 항목 수. Data tick마다 낸다.
    let send_queue = gauge!("send_queue_len", "link" => peer_kind);
    let mut recv_buf = BytesMut::with_capacity(CHUNK);
    let mut received = Vec::new();
    let mut send_buf = BytesMut::with_capacity(CHUNK);
    // peer를 하나씩 처리하므로 작업용 Vec은 루프에 한 벌만 두고 peer들이 같이 쓴다. 쓸 때마다 비운다.
    let mut msgs = Vec::with_capacity(MAX_MSGS_PER_PACKET); // 받은 패킷의 메시지
    let mut payloads = Vec::new(); // 앱에 올릴 (채널, payload)
    let mut sendable = Vec::new(); // poll이 채널에서 꺼낸 메시지
    let mut packets = Vec::new(); // poll이 만든 패킷
    let mut outbox = Vec::new(); // flush와 tick에서 여러 peer의 패킷을 모아 send_batch로 한 번에 보낼 (주소, 패킷)
    let mut interval = tokio::time::interval(tick_interval);
    // 밀린 tick을 몰아서 돌면 tick당 예산이 무너진다.
    let mut large_interval = tokio::time::interval(large::LARGE_TICK);
    large_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut failed: Vec<(SocketAddr, DisconnectReason)> = Vec::new();

    // events가 닫혔으면 앱이 끝난 것이므로 같이 끝낸다.
    loop {
        tokio::select! {
            res = socket.recv_batch(&mut recv_buf, &mut received) => {
                res?;
                for (addr, datagram) in received.drain(..) {
                    let packet = match Packet::decode(datagram, &mut msgs) {
                        Ok(packet) => packet,
                        Err(e) => {
                            warn!(peer = %addr, error = %e, "malformed packet");
                            continue;
                        }
                    };
                    let now = Instant::now();
                    match packet {
                        // 1. Client: Request -> Server: Challenge
                        // 상태를 남기지 않고 challenge로 답만 한다. 같은 epoch 안에서는 같은 request에 같은 challenge가 간다.
                        Packet::Control(Control::Request { client_salt }) => {
                            let epoch = challenge_epoch(started, now);
                            let challenge = Control::Challenge { client_salt, server_salt: server_salt(&secret, epoch, addr, client_salt) };
                            socket.send(addr, [challenge.encode()]).await;
                        }
                        // 2. Client: Response -> Server: Connected
                        Packet::Control(Control::Response { client_salt, server_salt: echoed }) => {
                            // 이 주소로 보낸 challenge를 받은 상대만 맞는 server_salt를 싣는다.
                            if !server_salt_matches(&secret, challenge_epoch(started, now), addr, client_salt, echoed) {
                                continue;
                            }
                            let token = client_salt ^ echoed;   // 서버 <-> 클라이언트 사이 서명용 토큰
                            match table.peers.get(&addr) {
                                // accept가 유실돼 같은 response가 다시 왔다. accept만 다시 보낸다.
                                Some(peer) if peer.token == token => {}
                                existing => {
                                    if existing.is_none() && max_peers.is_some_and(|max| table.peers.len() >= max) {
                                        refused.increment(1);
                                        continue;
                                    }
                                    // 같은 주소에서 새 token이 오면 상대가 다시 시작한 것이다. 이전 연결은 끊는다.
                                    if existing.is_some()
                                        && socket.disconnected(&events, addr, DisconnectReason::Replaced).is_err()
                                    {
                                        return Ok(());
                                    }
                                    table.insert(addr, token, now);
                                    let tx = PeerSender::udp(addr, token, out_tx.clone());
                                    if events.send(Event::Connected { peer: PeerId::Udp(addr), tx }).is_err() {
                                        return Ok(());
                                    }
                                }
                            }
                            socket.send(addr, [Control::Accept { token }.encode()]).await;
                        }
                        // 3. Client: Disconnect
                        Packet::Control(Control::Disconnect { token }) => {
                            if table.peers.get(&addr).is_some_and(|peer| peer.token == token) {
                                table.peers.remove(&addr);
                                if socket.disconnected(&events, addr, DisconnectReason::Remote).is_err() {
                                    return Ok(());
                                }
                            }
                        }
                        // 서버가 보내는 패킷이 서버에 왔다.
                        Packet::Control(Control::Challenge { .. } | Control::Accept { .. }) => {}
                        Packet::Slice(slice) => {
                            let Some(peer) = table.touch(addr, slice.token, now) else {
                                continue;
                            };
                            // SLICE_ACK은 다음 tick에 한 번에 보낸다.
                            peer.receive_slice(&slice, &mut payloads);
                            for (channel, payload) in payloads.drain(..) {
                                if events.send(Event::Message { peer: PeerId::Udp(addr), channel, payload }).is_err() {
                                    return Ok(());
                                }
                            }
                        }
                        Packet::Fragment(frag) => {
                            let Some(peer) = table.touch(addr, frag.token, now) else {
                                continue;
                            };
                            peer.receive_fragment(&frag, &mut payloads);
                            for (channel, payload) in payloads.drain(..) {
                                if events.send(Event::Message { peer: PeerId::Udp(addr), channel, payload }).is_err() {
                                    return Ok(());
                                }
                            }
                        }
                        Packet::SliceAck { token, chunk_id, received } => {
                            let Some(peer) = table.touch(addr, token, now) else {
                                continue;
                            };
                            // 반영과 다음 chunk 시작은 tick에서 한다.
                            peer.on_slice_ack(chunk_id, received);
                        }
                        Packet::Data(header) => {
                            // 같은 주소의 이전 연결이 보낸 패킷은 버린다. last_seen도 갱신하지 않는다.
                            let Some(peer) = table.touch(addr, header.token, now) else {
                                continue;
                            };
                            peer.receive(&header, msgs.drain(..), now, &mut payloads, &mut send_buf, &mut packets);
                            socket.send(addr, packets.drain(..)).await;
                            for (channel, payload) in payloads.drain(..) {
                                if events.send(Event::Message { peer: PeerId::Udp(addr), channel, payload }).is_err() {
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
            Some(first) = out_rx.recv() => {
                for (addr, token, out) in batch(first, &mut out_rx) {
                    // 앱이 이전 연결의 tx로 보낸 메시지는 같은 주소의 새 연결로 보내지 않는다.
                    let Some(peer) = table.peers.get_mut(&addr).filter(|peer| peer.token == token) else {
                        continue;
                    };
                    let flush = out.apply(peer);
                    if flush && peer.has_unflushed() {
                        match peer.poll(Instant::now(), &mut send_buf, &mut sendable, &mut packets) {
                            Ok(()) => outbox.extend(packets.drain(..).map(|packet| (addr, packet))),
                            Err(reason) => failed.push((addr, reason)),
                        }
                    }
                }
                socket.send_batch(&mut outbox).await;
            }
            _ = interval.tick() => {
                socket.tick_rcvbuf();
                send_queue.set(out_rx.len() as f64);
                let now = Instant::now();
                for (addr, token) in table.remove_expired(now) {
                    socket.send_disconnect(addr, token).await;
                    if socket.disconnected(&events, addr, DisconnectReason::Timeout).is_err() {
                        return Ok(());
                    }
                }
                for (addr, peer) in &mut table.peers {
                    match peer.poll(now, &mut send_buf, &mut sendable, &mut packets) {
                        Ok(()) => outbox.extend(packets.drain(..).map(|packet| (*addr, packet))),
                        Err(reason) => failed.push((*addr, reason)),
                    }
                }
                socket.send_batch(&mut outbox).await;
            }
            _ = large_interval.tick() => {
                let now = Instant::now();
                for (addr, peer) in &mut table.peers {
                    let acked = peer.poll_large(now, &mut send_buf, &mut packets);
                    outbox.extend(packets.drain(..).map(|packet| (*addr, packet)));
                    if acked && events.send(Event::LargeAcked { peer: PeerId::Udp(*addr) }).is_err() {
                        return Ok(());
                    }
                }
                socket.send_batch(&mut outbox).await;
            }
            _ = &mut shutdown => {
                // 남은 peer에 disconnect를 보내고, TCP처럼 앱에도 Disconnected를 보낸다 (ADR 0002).
                // disconnect가 모두 유실되면 상대는 자기 timeout으로 끊는다.
                for (addr, peer) in &table.peers {
                    socket.send_disconnect(*addr, peer.token).await;
                    let _ = socket.disconnected(&events, *addr, DisconnectReason::Shutdown);
                }
                return Ok(());
            }
        }
        for (addr, reason) in failed.drain(..) {
            if let Some(peer) = table.peers.remove(&addr) {
                socket.send_disconnect(addr, peer.token).await;
            }
            if socket.disconnected(&events, addr, reason).is_err() {
                return Ok(());
            }
        }
    }
}

/// server에 request를 tick마다 보내고, challenge를 받으면 response로 바꿔 보낸다.
/// accept를 받으면 Connected를 보내고, 그 연결 하나로 serve와 같이 주고받는다.
/// timeout 안에 accept가 없으면 Error::Timeout을 돌려준다. 연결이 끊기거나 shutdown이 끝나면 Disconnected를 보내고 Ok로 끝난다.
/// peer_kind는 serve와 같다.
pub async fn connect<F: Future>(
    socket: UdpSocket,
    peer_kind: &'static str,
    server: SocketAddr,
    events: mpsc::UnboundedSender<Event>,
    shutdown: F,
    timeout: Duration,
    tick_interval: Duration,
) -> Result<()> {
    let socket = Socket::new(socket, peer_kind);
    let mut shutdown = std::pin::pin!(shutdown);
    // 같은 주소에서 다시 연결해도 상대가 새 연결로 알아보도록 연결마다 다른 값을 쓴다.
    let client_salt = RandomState::new().build_hasher().finish(); // 무작위 난수로 client salt 생성
    // 지금 반복해서 보내는 패킷이 곧 핸드셰이크 상태다.
    let mut sending = Control::Request { client_salt };
    let deadline = Instant::now() + timeout;
    let mut interval = tokio::time::interval(tick_interval);
    let mut recv_buf = BytesMut::with_capacity(CHUNK);
    let mut send_buf = BytesMut::with_capacity(CHUNK);
    // 작업용 Vec. serve와 같다
    let mut msgs = Vec::with_capacity(MAX_MSGS_PER_PACKET); // 받은 패킷의 메시지
    let mut payloads = Vec::new(); // 앱에 올릴 (채널, payload)
    let mut sendable = Vec::new(); // poll이 채널에서 꺼낸 메시지
    let mut packets = Vec::new(); // poll이 만든 패킷

    // request loop (Client to Server)
    let token = loop {
        recv_buf.reserve(MAX_PACKET_SIZE);
        tokio::select! {
            // 매 틱마다 서버에게 Request 패킷을 보낸다.
            _ = interval.tick() => {
                if Instant::now() >= deadline {
                    return Err(Error::Timeout);
                }
                socket.send_to(&sending.encode(), server).await?;
            }
            res = socket.recv(&mut recv_buf) => {
                let (len, addr) = res?;
                let datagram = recv_buf.split_to(len).freeze();
                if addr != server {
                    continue;
                }
                let Ok(Packet::Control(control)) = Packet::decode(datagram, &mut msgs) else {
                    continue;
                };
                match (sending, control) {
                    // Request를 전송하고 내 client_salt가 실린 Challenge를 받았다면 Response 상태로 전이한다.
                    (Control::Request { .. }, Control::Challenge { client_salt: echoed, server_salt }) if echoed == client_salt => {
                        sending = Control::Response { client_salt, server_salt };
                    }
                    // Response를 전송하고 내 token이 실린 Accept를 받았다면 Connect 상태로 전이한다.
                    (Control::Response { server_salt, .. }, Control::Accept { token }) if token == client_salt ^ server_salt => break token,
                    // 상태에 맞지 않는 패킷(늦게 온 중복 challenge 등)은 버린다.
                    _ => {}
                }
            }
            _ = &mut shutdown => return Ok(()),
        }
    };

    let mut peer = Peer::new(server, token, Instant::now(), &LinkCounters::new(peer_kind));
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<(SocketAddr, u64, Out)>();
    let mut large_interval = tokio::time::interval(large::LARGE_TICK);
    large_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let tx = PeerSender::udp(server, token, out_tx.clone());
    // events가 닫혔으면 앱이 끝난 것이므로 같이 끝낸다.
    if events
        .send(Event::Connected {
            peer: PeerId::Udp(server),
            tx,
        })
        .is_err()
    {
        return Ok(());
    }

    let reason = loop {
        recv_buf.reserve(MAX_PACKET_SIZE);
        tokio::select! {
            res = socket.recv(&mut recv_buf) => {
                let (len, addr) = res?;
                let datagram = recv_buf.split_to(len).freeze();
                if addr != server {
                    continue;
                }
                let packet = match Packet::decode(datagram, &mut msgs) {
                    Ok(packet) => packet,
                    Err(e) => {
                        warn!(peer = %addr, error = %e, "malformed packet");
                        continue;
                    }
                };
                let now = Instant::now();
                match packet {
                    Packet::Control(Control::Disconnect { token: t }) if t == token => break DisconnectReason::Remote,
                    // 핸드셰이크 뒤 늦게 온 challenge와 accept, 다른 연결의 disconnect
                    Packet::Control(..) => {}
                    Packet::Slice(slice) if slice.token != token => {}
                    Packet::Slice(slice) => {
                        peer.touch(now);
                        peer.receive_slice(&slice, &mut payloads);
                        for (channel, payload) in payloads.drain(..) {
                            if events.send(Event::Message { peer: PeerId::Udp(server), channel, payload }).is_err() {
                                return Ok(());
                            }
                        }
                    }
                    Packet::Fragment(frag) if frag.token != token => {}
                    Packet::Fragment(frag) => {
                        peer.touch(now);
                        peer.receive_fragment(&frag, &mut payloads);
                        for (channel, payload) in payloads.drain(..) {
                            if events.send(Event::Message { peer: PeerId::Udp(server), channel, payload }).is_err() {
                                return Ok(());
                            }
                        }
                    }
                    Packet::SliceAck { token: t, .. } if t != token => {}
                    Packet::SliceAck { chunk_id, received, .. } => {
                        peer.touch(now);
                        peer.on_slice_ack(chunk_id, received);
                    }
                    // 서버가 끊고 새로 시작했으면 그 패킷은 이 연결의 것이 아니다.
                    Packet::Data(header) if header.token != token => {}
                    Packet::Data(header) => {
                        peer.touch(now);
                        peer.receive(&header, msgs.drain(..), now, &mut payloads, &mut send_buf, &mut packets);
                        socket.send(server, packets.drain(..)).await;
                        for (channel, payload) in payloads.drain(..) {
                            if events.send(Event::Message { peer: PeerId::Udp(server), channel, payload }).is_err() {
                                return Ok(());
                            }
                        }
                    }
                }
            }
            Some((_, _, out)) = out_rx.recv() => {
                let flush = out.apply(&mut peer);
                if flush && peer.has_unflushed() {
                    match peer.poll(Instant::now(), &mut send_buf, &mut sendable, &mut packets) {
                        Ok(()) => socket.send(server, packets.drain(..)).await,
                        Err(reason) => break reason,
                    }
                }
            }
            _ = interval.tick() => {
                socket.tick_rcvbuf();
                let now = Instant::now();
                if peer.is_expired(now, timeout) {
                    break DisconnectReason::Timeout;
                }
                match peer.poll(now, &mut send_buf, &mut sendable, &mut packets) {
                    Ok(()) => socket.send(server, packets.drain(..)).await,
                    Err(reason) => break reason,
                }
            }
            _ = large_interval.tick() => {
                let acked = peer.poll_large(Instant::now(), &mut send_buf, &mut packets);
                socket.send(server, packets.drain(..)).await;
                if acked && events.send(Event::LargeAcked { peer: PeerId::Udp(server) }).is_err() {
                    return Ok(());
                }
            }
            _ = &mut shutdown => {
                // 앱이 끝나기 전에 넣어 둔 메시지(node가 넘겨주며 hub로 되돌린 entity 메시지 등)를 한 번 보내고, 루프를 나가 disconnect를 보낸다.
                // ack을 기다리지 않으니 유실되면 그 메시지는 잃는다(docs/adr/0023). disconnect가 모두 유실되면 서버는 자기 timeout으로 끊는다.
                while let Ok((_, _, out)) = out_rx.try_recv() {
                    out.apply(&mut peer);
                }
                if peer.has_unflushed() && peer.poll(Instant::now(), &mut send_buf, &mut sendable, &mut packets).is_ok() {
                    socket.send(server, packets.drain(..)).await;
                }
                break DisconnectReason::Shutdown;
            }
        }
    };
    // 서버가 끊었으면 서버에는 이미 이 연결이 없다.
    if reason != DisconnectReason::Remote {
        socket.send_disconnect(server, token).await;
    }
    let _ = socket.disconnected(&events, server, reason);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;
    use packet::{Msg, MsgChannel, PacketHeader};

    #[tokio::test]
    async fn recv_batch_preserves_sources_and_order_and_drops_oversized() {
        for host in ["127.0.0.1:0", "[::1]:0"] {
            let receiver = Socket::new(bind(host).await.unwrap(), "test");
            let dest = receiver.inner.local_addr().unwrap();
            let senders = [
                UdpSocket::bind(host).await.unwrap(),
                UdpSocket::bind(host).await.unwrap(),
            ];
            let sources = senders.each_ref().map(|s| s.local_addr().unwrap());
            for seq in 0..75 {
                for (i, sender) in senders.iter().enumerate() {
                    if (i, seq) == (0, 32) {
                        sender.send_to(&[0xff; 1500], dest).await.unwrap();
                    }
                    let payload = [seq; MAX_PACKET_SIZE];
                    let len = if seq == 74 { MAX_PACKET_SIZE } else { i + 1 };
                    sender.send_to(&payload[..len], dest).await.unwrap();
                }
            }
            let mut next = [0u8; 2];
            let mut buf = BytesMut::new();
            let mut batch = Vec::new();
            tokio::time::timeout(Duration::from_secs(1), async {
                while next != [75, 75] {
                    receiver.recv_batch(&mut buf, &mut batch).await.unwrap();
                    for (addr, data) in batch.drain(..) {
                        let i = sources.iter().position(|source| *source == addr).unwrap();
                        let seq = next[i];
                        let len = if seq == 74 { MAX_PACKET_SIZE } else { i + 1 };
                        assert_eq!(&*data, &[seq; MAX_PACKET_SIZE][..len]);
                        next[i] += 1;
                    }
                }
            })
            .await
            .expect("timed out draining datagrams");
        }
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
        spawn_serve_capped(timeout, tick_interval, None).await
    }

    async fn spawn_serve_capped(
        timeout: Duration,
        tick_interval: Duration,
        max_peers: Option<usize>,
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
            "test",
            events_tx,
            async move {
                let _ = shutdown_rx.await;
            },
            timeout,
            tick_interval,
            max_peers,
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
    fn data(token: u64, seq: u16, payload: &'static [u8]) -> BytesMut {
        encode(
            PacketHeader::new(token, seq, u16::MAX, 0),
            &[Msg {
                channel: MsgChannel::Unreliable,
                msg_id: 0,
                head: Bytes::new(),
                payload: Bytes::from_static(payload),
            }],
        )
    }

    /// wait 안에 keep이 고른 패킷이 오면 그 패킷과 메시지를 돌려준다. 고르지 않은 패킷은 건너뛴다.
    async fn recv_packet(
        sock: &UdpSocket,
        wait: Duration,
        keep: impl Fn(&Packet, &[Msg]) -> bool,
    ) -> Option<(Packet, Vec<Msg>)> {
        let mut buf = [0u8; MAX_PACKET_SIZE];
        let mut msgs = Vec::new();
        tokio::time::timeout(wait, async {
            loop {
                let n = sock.recv(&mut buf).await.unwrap();
                let packet = Packet::decode(Bytes::copy_from_slice(&buf[..n]), &mut msgs).unwrap();
                if keep(&packet, &msgs) {
                    return (packet, msgs);
                }
            }
        })
        .await
        .ok()
    }

    /// 메시지가 든 데이터 패킷만 돌려준다. ack만 든 패킷(heartbeat)은 건너뛴다.
    async fn recv_msgs(sock: &UdpSocket, wait: Duration) -> Option<(PacketHeader, Vec<Msg>)> {
        let packet = recv_packet(sock, wait, |p, msgs| {
            matches!(p, Packet::Data(_)) && !msgs.is_empty()
        });
        match packet.await? {
            (Packet::Data(header), msgs) => Some((header, msgs)),
            _ => unreachable!(),
        }
    }

    async fn client_socket(server_addr: SocketAddr) -> UdpSocket {
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client.connect(server_addr).await.unwrap();
        client
    }

    /// request를 보내고, 받은 challenge의 server_salt를 돌려준다.
    async fn request(client: &UdpSocket, client_salt: u64) -> u64 {
        client
            .send(&Control::Request { client_salt }.encode())
            .await
            .unwrap();
        let challenge = recv_packet(
            client,
            Duration::from_secs(1),
            |p, _| matches!(p, Packet::Control(Control::Challenge { client_salt: c, .. }) if *c == client_salt),
        );
        match challenge.await.expect("timed out waiting for challenge") {
            (Packet::Control(Control::Challenge { server_salt, .. }), _) => server_salt,
            _ => unreachable!(),
        }
    }

    /// request → challenge → response → accept. 연결의 token을 돌려준다.
    async fn handshake(client: &UdpSocket, client_salt: u64) -> u64 {
        let server_salt = request(client, client_salt).await;
        client
            .send(
                &Control::Response {
                    client_salt,
                    server_salt,
                }
                .encode(),
            )
            .await
            .unwrap();
        let token = client_salt ^ server_salt;
        let accept = Packet::Control(Control::Accept { token });
        recv_packet(client, Duration::from_secs(1), |p, _| *p == accept)
            .await
            .expect("timed out waiting for accept");
        token
    }

    #[tokio::test]
    async fn serve_connect_message_and_reply() {
        // tick 사이에 보낸 것이 다음 tick에 나가는지 본다. tick은 테스트 단계 사이의 간격보다 길다.
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(10), Duration::from_millis(300)).await;

        let client = client_socket(server_addr).await;
        let client_addr = client.local_addr().unwrap();
        let token = handshake(&client, 7).await;

        let tx = match recv_event(&mut events_rx).await.unwrap() {
            Event::Connected { peer, tx } => {
                assert_eq!(peer, PeerId::Udp(client_addr));
                tx
            }
            _ => panic!("expected Event::Connected"),
        };

        client.send(&data(token, 0, b"hello")).await.unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { peer, channel: Channel::Unreliable, payload } if peer == PeerId::Udp(client_addr) && payload == "hello"
        ));

        // 메시지가 든 패킷의 ack는 다음 tick에 나간다.
        // serve가 시작할 때 interval의 첫 tick이 heartbeat(ack = u16::MAX)를 먼저 보낼 수 있어 건너뛴다.
        let acks_hello =
            |p: &Packet, _: &[Msg]| matches!(p, Packet::Data(header) if header.ack == 0);
        let ack = recv_packet(&client, Duration::from_secs(1), acks_hello).await;
        assert!(matches!(ack, Some((Packet::Data(_), msgs)) if msgs.is_empty()));

        client.send(&data(token, 1, b"world")).await.unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { payload, .. } if payload == "world"
        ));

        // 방금 tick이 지났으므로, 앱이 이어 보낸 두 메시지는 다음 tick에 한 패킷으로 나간다.
        tx.send(Channel::Unreliable, Bytes::from_static(b"reply"))
            .unwrap();
        tx.send(Channel::Unreliable, Bytes::from_static(b"reply2"))
            .unwrap();
        let (header, msgs) = recv_msgs(&client, Duration::from_secs(1))
            .await
            .expect("timed out waiting for reply");
        // 클라이언트의 seq 1과 그 앞의 seq 0을 ack한다.
        assert_eq!((header.ack, header.ack_bits), (1, 0b1));
        let reply = |payload| Msg {
            channel: MsgChannel::Unreliable,
            msg_id: 0,
            head: Bytes::new(),
            payload: Bytes::from_static(payload),
        };
        assert_eq!(msgs, vec![reply(b"reply"), reply(b"reply2")]);

        // shutdown 시 남은 peer에 disconnect 패킷과 Disconnected를 보내고 종료한다.
        // events sender가 drop되어 그 뒤 recv()는 None을 반환한다.
        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
        let disconnect = Packet::Control(Control::Disconnect { token });
        assert!(
            recv_packet(&client, Duration::from_secs(1), |p, _| *p == disconnect)
                .await
                .is_some()
        );
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected { peer, reason: DisconnectReason::Shutdown } if peer == PeerId::Udp(client_addr)
        ));
        assert!(recv_event(&mut events_rx).await.is_none());
    }

    /// interval의 첫 tick은 serve가 시작하고 1ms쯤 뒤에 온다. 그 전에 연결하면 그 tick의 heartbeat가 연결 뒤에 나온다.
    /// Data 패킷이 나오지 않는 것을 보는 테스트는 이만큼 기다린 뒤 연결한다.
    const FIRST_TICK: Duration = Duration::from_millis(20);

    #[tokio::test]
    async fn serve_flush_sends_queued_messages_in_one_packet_before_tick() {
        // 첫 tick이 지난 뒤 연결하고 tick이 테스트보다 길어서, Data 패킷은 flush만 보낼 수 있다.
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(10), Duration::from_secs(10)).await;
        tokio::time::sleep(FIRST_TICK).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 7).await;
        let tx = expect_connected(&mut events_rx).await;

        tx.send(Channel::Unreliable, Bytes::from_static(b"a"))
            .unwrap();
        tx.send(Channel::Unreliable, Bytes::from_static(b"b"))
            .unwrap();
        tx.flush().unwrap();

        let (_, msgs) = recv_msgs(&client, Duration::from_millis(200))
            .await
            .expect("flush did not send before the next tick");
        let payloads: Vec<_> = msgs.iter().map(|m| &m.payload[..]).collect();
        assert_eq!(payloads, [b"a", b"b"]);

        // 새 메시지가 없으면 다시 flush해도 나오지 않는다.
        tx.flush().unwrap();
        let data = recv_packet(&client, Duration::from_millis(100), |p, _| {
            matches!(p, Packet::Data(_))
        });
        assert_eq!(data.await, None, "flush sent without new messages");

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_flush_sends_no_data_packet_without_new_data_messages() {
        // 첫 tick이 지난 뒤 연결하고 tick이 테스트보다 길어서, Data 패킷은 flush만 보낼 수 있다.
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(10), Duration::from_secs(10)).await;
        tokio::time::sleep(FIRST_TICK).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 7).await;
        let tx = expect_connected(&mut events_rx).await;
        let data = || {
            recv_packet(&client, Duration::from_millis(100), |p, _| {
                matches!(p, Packet::Data(_))
            })
        };

        // 보낸 것이 없으면 ack만 든 패킷도 나오지 않는다.
        tx.flush().unwrap();
        assert_eq!(data().await, None, "flush sent without messages");

        // Large는 LARGE_TICK에 Slice로만 나간다.
        tx.send(Channel::Large, Bytes::from_static(b"large"))
            .unwrap();
        tx.flush().unwrap();
        assert_eq!(data().await, None, "flush sent for a Large message");

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_send_now_sends_before_tick() {
        // tick이 테스트보다 길어서, 첫 tick의 heartbeat 뒤로는 send_now만 보낼 수 있다.
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(10), Duration::from_secs(10)).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 7).await;
        let tx = expect_connected(&mut events_rx).await;

        tx.send_now(Channel::Unreliable, Bytes::from_static(b"a"))
            .unwrap();

        let (_, msgs) = recv_msgs(&client, Duration::from_millis(200))
            .await
            .expect("send_now did not send before the next tick");
        let payloads: Vec<_> = msgs.iter().map(|m| &m.payload[..]).collect();
        assert_eq!(payloads, [b"a"]);

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_peer_timeout_and_ignore_send_after_expire() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_millis(80), Duration::from_millis(20)).await;

        let client = client_socket(server_addr).await;
        let client_addr = client.local_addr().unwrap();
        let token = handshake(&client, 1).await;
        let tx = expect_connected(&mut events_rx).await;

        // timeout 경과 후 Disconnected가 발행된다.
        match recv_event(&mut events_rx).await.unwrap() {
            Event::Disconnected { peer, reason } => {
                assert_eq!(peer, PeerId::Udp(client_addr));
                assert_eq!(reason, DisconnectReason::Timeout);
            }
            _ => panic!("expected Event::Disconnected"),
        }
        // 끊으면서 같은 token의 disconnect를 10번 보낸다.
        let disconnect = Packet::Control(Control::Disconnect { token });
        for _ in 0..DISCONNECT_REPEAT {
            recv_packet(&client, Duration::from_secs(1), |p, _| *p == disconnect)
                .await
                .expect("fewer disconnects than DISCONNECT_REPEAT");
        }
        assert!(
            recv_packet(&client, Duration::from_millis(60), |p, _| *p == disconnect)
                .await
                .is_none(),
            "more disconnects than DISCONNECT_REPEAT"
        );

        // 만료된 peer로 보낸 패킷은 송신하지 않고 무시된다.
        let _ = tx.send(Channel::Unreliable, Bytes::from_static(b"late"));
        assert!(
            recv_msgs(&client, Duration::from_millis(60))
                .await
                .is_none(),
            "expired peer must not receive messages"
        );

        // 만료 뒤에는 데이터를 보내도 버리고, 다시 connect해야 연결된다.
        client.send(&data(token, 0, b"back")).await.unwrap();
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

        tx1.send(Channel::Unreliable, Bytes::from_static(b"to-1"))
            .unwrap();
        tx2.send(Channel::Unreliable, Bytes::from_static(b"to-2"))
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
        let server_salt = request(&client, 1).await;
        client
            .send(
                &Control::Response {
                    client_salt: 1,
                    server_salt,
                }
                .encode(),
            )
            .await
            .unwrap();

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

        // 다른 프로그램의 datagram, 연결 없이 보낸 데이터
        client.send(b"hello").await.unwrap();
        client.send(&data(0, 0, b"early")).await.unwrap();

        // 버린 datagram은 이벤트를 내지 않으므로 첫 이벤트가 핸드셰이크의 Connected다.
        let token = handshake(&client, 1).await;
        expect_connected(&mut events_rx).await;

        // 연결의 token이 맞아도 전송 중 손상된 패킷은 버린다.
        let mut corrupted = data(token, 1, b"bad");
        let last = corrupted.len() - 1;
        corrupted[last] ^= 0b1;
        client.send(&corrupted).await.unwrap();
        client.send(&data(token, 2, b"ok")).await.unwrap();
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Message { payload, .. } if payload == "ok"
        ));

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_request_does_not_connect() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        // 첫 패킷 하나로는 연결되지 않는다.
        let client = client_socket(server_addr).await;
        client
            .send(&Control::Request { client_salt: 1 }.encode())
            .await
            .unwrap();
        assert_no_event(&mut events_rx).await;

        // 연결된 주소에서 다른 client_salt의 첫 패킷이 와도 이전 연결을 끊지 않는다.
        let other = client_socket(server_addr).await;
        handshake(&other, 1).await;
        expect_connected(&mut events_rx).await;
        other
            .send(&Control::Request { client_salt: 2 }.encode())
            .await
            .unwrap();
        assert_no_event(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_ignores_response_with_wrong_server_salt() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;
        let client = client_socket(server_addr).await;
        let response = |client_salt, server_salt| {
            Control::Response {
                client_salt,
                server_salt,
            }
            .encode()
        };

        // challenge를 받지 않은 소켓은 server_salt를 짐작할 수밖에 없다.
        client.send(&response(1, 2)).await.unwrap();
        assert_no_event(&mut events_rx).await;

        // challenge를 받았어도 다른 값을 실으면 연결되지 않는다.
        let server_salt = request(&client, 1).await;
        client.send(&response(1, server_salt ^ 1)).await.unwrap();
        assert_no_event(&mut events_rx).await;

        client.send(&response(1, server_salt)).await.unwrap();
        expect_connected(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_ignores_response_from_other_address() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;
        let a = client_socket(server_addr).await;
        let b = client_socket(server_addr).await;

        // a가 받은 challenge의 두 salt를 b가 보낸다. server_salt는 a의 주소로 계산됐다.
        let server_salt = request(&a, 1).await;
        let response = Control::Response {
            client_salt: 1,
            server_salt,
        }
        .encode();
        b.send(&response).await.unwrap();
        assert_no_event(&mut events_rx).await;

        a.send(&response).await.unwrap();
        expect_connected(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[test]
    fn server_salt_matches_current_and_previous_epoch_only() {
        let secret = RandomState::new();
        let addr: SocketAddr = "127.0.0.1:9".parse().unwrap();
        let salt = server_salt(&secret, 7, addr, 1);

        assert!(server_salt_matches(&secret, 7, addr, 1, salt));
        assert!(server_salt_matches(&secret, 8, addr, 1, salt));
        assert!(!server_salt_matches(&secret, 9, addr, 1, salt));
    }

    #[tokio::test]
    async fn serve_accepts_response_to_earlier_duplicate_challenge() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;
        let client = client_socket(server_addr).await;

        // 서버는 challenge를 기억하지 않는다. 같은 request를 다시 보낸 뒤에도 앞 challenge로 만든 response가 맞는다.
        let server_salt = request(&client, 1).await;
        request(&client, 1).await;
        client
            .send(
                &Control::Response {
                    client_salt: 1,
                    server_salt,
                }
                .encode(),
            )
            .await
            .unwrap();
        let accept = Packet::Control(Control::Accept {
            token: 1 ^ server_salt,
        });
        recv_packet(&client, Duration::from_secs(1), |p, _| *p == accept)
            .await
            .expect("timed out waiting for accept");
        expect_connected(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_ignores_unpadded_request() {
        let (server_addr, _events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;
        let client = client_socket(server_addr).await;

        // crc32 + type + client_salt만 있는 request에는 그보다 큰 challenge로 답하지 않는다.
        let mut unpadded =
            Control::Request { client_salt: 1 }.encode()[..packet::CRC_LEN + 1 + 8].to_vec();
        packet::write_crc(&mut unpadded);
        client.send(&unpadded).await.unwrap();
        let challenge = recv_packet(&client, Duration::from_millis(100), |p, _| {
            matches!(p, Packet::Control(Control::Challenge { .. }))
        });
        assert!(challenge.await.is_none());

        // 패딩한 request에는 답한다.
        request(&client, 1).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_resends_accept_for_repeated_response() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 5).await;
        expect_connected(&mut events_rx).await;

        // accept가 유실된 상황: 같은 token의 response에는 accept만 다시 보내고 새 연결로 보지 않는다.
        handshake(&client, 5).await;
        assert_no_event(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_resets_peer_on_new_token() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = client_socket(server_addr).await;
        let old_token = handshake(&client, 1).await;
        expect_connected(&mut events_rx).await;

        // msg_id 1은 0을 기다리며 붙잡힌다.
        let held = Msg {
            channel: MsgChannel::Ordered,
            msg_id: 1,
            head: Bytes::new(),
            payload: Bytes::from_static(b"held"),
        };
        client
            .send(&encode(
                PacketHeader::new(old_token, 0, u16::MAX, 0),
                &[held],
            ))
            .await
            .unwrap();

        // 클라이언트가 다시 시작했다: 이전 연결을 끊고 수신 상태를 새로 만든다.
        let new_token = handshake(&client, 2).await;
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected {
                reason: DisconnectReason::Replaced,
                ..
            }
        ));
        expect_connected(&mut events_rx).await;

        let first = Msg {
            channel: MsgChannel::Ordered,
            msg_id: 0,
            head: Bytes::new(),
            payload: Bytes::from_static(b"first"),
        };
        client
            .send(&encode(
                PacketHeader::new(new_token, 0, u16::MAX, 0),
                &[first],
            ))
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
    async fn serve_ignores_response_from_new_address_when_full() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve_capped(Duration::from_secs(5), Duration::from_millis(50), Some(1)).await;

        let first = client_socket(server_addr).await;
        handshake(&first, 1).await;
        expect_connected(&mut events_rx).await;

        // request에는 여전히 challenge로 답하지만 response로 peer를 만들지 않는다.
        let second = client_socket(server_addr).await;
        let server_salt = request(&second, 2).await;
        second
            .send(
                &Control::Response {
                    client_salt: 2,
                    server_salt,
                }
                .encode(),
            )
            .await
            .unwrap();
        let accept = recv_packet(&second, Duration::from_millis(200), |p, _| {
            matches!(p, Packet::Control(Control::Accept { .. }))
        });
        assert!(accept.await.is_none(), "accept sent past the peer limit");
        assert_no_event(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_replaces_peer_when_full() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve_capped(Duration::from_secs(5), Duration::from_millis(50), Some(1)).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 1).await;
        expect_connected(&mut events_rx).await;

        handshake(&client, 2).await;
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected {
                reason: DisconnectReason::Replaced,
                ..
            }
        ));
        expect_connected(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_drops_data_from_previous_connection() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = client_socket(server_addr).await;
        let old_token = handshake(&client, 1).await;
        expect_connected(&mut events_rx).await;
        let new_token = handshake(&client, 2).await;
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected {
                reason: DisconnectReason::Replaced,
                ..
            }
        ));
        expect_connected(&mut events_rx).await;

        // 이전 연결이 보낸 패킷이 재연결 뒤에 도착했다.
        let old = Msg {
            channel: MsgChannel::Ordered,
            msg_id: 1,
            head: Bytes::new(),
            payload: Bytes::from_static(b"old"),
        };
        client
            .send(&encode(
                PacketHeader::new(old_token, 7, u16::MAX, 0),
                &[old],
            ))
            .await
            .unwrap();
        let new = [
            Msg {
                channel: MsgChannel::Ordered,
                msg_id: 0,
                head: Bytes::new(),
                payload: Bytes::from_static(b"a"),
            },
            Msg {
                channel: MsgChannel::Ordered,
                msg_id: 1,
                head: Bytes::new(),
                payload: Bytes::from_static(b"b"),
            },
        ];
        client
            .send(&encode(PacketHeader::new(new_token, 0, u16::MAX, 0), &new))
            .await
            .unwrap();

        for expected in ["a", "b"] {
            assert!(matches!(
                recv_event(&mut events_rx).await.unwrap(),
                Event::Message { payload, .. } if payload == expected
            ));
        }
        assert_no_event(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_drops_send_from_previous_connection() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 1).await;
        let old_tx = expect_connected(&mut events_rx).await;
        handshake(&client, 2).await;
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected {
                reason: DisconnectReason::Replaced,
                ..
            }
        ));
        let new_tx = expect_connected(&mut events_rx).await;

        // 앱이 Replaced를 처리하기 전에 이전 연결의 tx로 보냈다.
        old_tx
            .send(Channel::Ordered, Bytes::from_static(b"old"))
            .unwrap();
        new_tx
            .send(Channel::Ordered, Bytes::from_static(b"new"))
            .unwrap();

        let (_, msgs) = recv_msgs(&client, Duration::from_secs(1)).await.unwrap();
        assert_eq!(
            msgs,
            [Msg {
                channel: MsgChannel::Ordered,
                msg_id: 0,
                head: Bytes::new(),
                payload: Bytes::from_static(b"new"),
            }]
        );

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_disconnects_on_disconnect_packet_with_same_token() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;

        let client = client_socket(server_addr).await;
        let client_addr = client.local_addr().unwrap();
        let token = handshake(&client, 3).await;
        expect_connected(&mut events_rx).await;

        // 이전 연결에서 늦게 온 disconnect는 무시한다.
        client
            .send(&Control::Disconnect { token: token ^ 1 }.encode())
            .await
            .unwrap();
        assert_no_event(&mut events_rx).await;

        client
            .send(&Control::Disconnect { token }.encode())
            .await
            .unwrap();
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
        let token = handshake(&client, 1).await;
        let tx = expect_connected(&mut events_rx).await;

        tx.send(Channel::Ordered, Bytes::from_static(b"r")).unwrap();
        let (first, first_msgs) = recv_msgs(&client, Duration::from_secs(1)).await.unwrap();
        assert_eq!(
            first_msgs,
            vec![Msg {
                channel: MsgChannel::Ordered,
                msg_id: 0,
                head: Bytes::new(),
                payload: Bytes::from_static(b"r"),
            }]
        );

        // ack하지 않으면 RTO 뒤 같은 메시지를 새 seq로 다시 보낸다.
        let (again, again_msgs) = recv_msgs(&client, Duration::from_secs(1)).await.unwrap();
        assert_eq!(again_msgs, first_msgs);
        assert_ne!(again.seq, first.seq);

        // 재전송 패킷을 ack하면 더 보내지 않는다.
        client
            .send(&encode(PacketHeader::new(token, 0, again.seq, 0), &[]))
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
    async fn serve_sends_head_and_payload_joined_also_when_retransmitted() {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(20)).await;

        let client = client_socket(server_addr).await;
        handshake(&client, 1).await;
        let tx = expect_connected(&mut events_rx).await;

        let head = Bytes::from_static(b"head");
        tx.send_with_head(Channel::Ordered, head.clone(), Bytes::from_static(b"-r"))
            .unwrap();
        tx.send_with_head(Channel::Unreliable, head, Bytes::from_static(b"-u"))
            .unwrap();
        tx.flush().unwrap();
        let arrived = |msgs: Vec<Msg>| {
            msgs.into_iter()
                .map(|m| (m.channel, m.payload))
                .collect::<Vec<_>>()
        };

        // net tick이 두 send 사이에 끼면 두 패킷으로 나뉘어 온다.
        let mut first = Vec::new();
        while first.len() < 2 {
            let (_, msgs) = recv_msgs(&client, Duration::from_secs(1)).await.unwrap();
            first.extend(arrived(msgs));
        }
        assert_eq!(
            first,
            [
                (MsgChannel::Ordered, Bytes::from_static(b"head-r")),
                (MsgChannel::Unreliable, Bytes::from_static(b"head-u"))
            ]
        );

        // ack하지 않으면 RTO 뒤 Ordered에 보관한 머리와 payload를 다시 이어 보낸다.
        let (_, again) = recv_msgs(&client, Duration::from_secs(1)).await.unwrap();
        assert_eq!(
            arrived(again),
            [(MsgChannel::Ordered, Bytes::from_static(b"head-r"))]
        );

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn serve_disconnects_peer_after_max_retries() {
        // 재시도 한도(RTO 150ms에서 두 배씩 늘어 1초에서 멈추는 간격 × 13회, 약 12초)가 timeout(20s)보다 먼저 온다.
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(20), Duration::from_millis(20)).await;

        let client = client_socket(server_addr).await;
        let client_addr = client.local_addr().unwrap();
        handshake(&client, 1).await;
        let tx = expect_connected(&mut events_rx).await;

        tx.send(Channel::Ordered, Bytes::from_static(b"r")).unwrap();
        let event = tokio::time::timeout(Duration::from_secs(20), events_rx.recv())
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

    #[tokio::test(start_paused = true)]
    async fn serve_sends_ack_from_receive_path_after_16_seq() {
        // peer가 없을 때 interval의 즉시 첫 tick을 처리한 뒤 실제 UDP I/O를 시작한다.
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(10), Duration::from_secs(10)).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        tokio::time::resume();

        let client = client_socket(server_addr).await;
        let token = handshake(&client, 7).await;
        expect_connected(&mut events_rx).await;

        for seq in 0..=16 {
            client.send(&data(token, seq, b"a")).await.unwrap();
        }
        recv_packet(&client, Duration::from_secs(1), |p, msgs| {
            matches!(p, Packet::Data(h) if h.ack == 16 && h.ack_bits == 0xFFFF) && msgs.is_empty()
        })
        .await
        .expect("no ack before the next tick");

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    /// (channel, msg_id, payload)를 패킷 하나씩 차례로 보내고, 앱에 올라온 Message payload를 모은다.
    /// 끝에 보낸 Unreliable "end"까지 받으면 앞의 패킷은 모두 처리된 것이다.
    async fn deliver(sends: &[(MsgChannel, u16, &'static str)]) -> Vec<Bytes> {
        let (server_addr, mut events_rx, shutdown_tx, handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(50)).await;
        let client = client_socket(server_addr).await;
        let token = handshake(&client, 1).await;
        expect_connected(&mut events_rx).await;

        let end = (MsgChannel::Unreliable, 0, "end");
        for (seq, (channel, msg_id, payload)) in sends.iter().chain([&end]).enumerate() {
            let msg = Msg {
                channel: *channel,
                msg_id: *msg_id,
                head: Bytes::new(),
                payload: Bytes::from_static(payload.as_bytes()),
            };
            let header = PacketHeader::new(token, seq as u16, u16::MAX, 0);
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
            (MsgChannel::Ordered, 1, "b"), // 0을 기다린다
            (MsgChannel::Ordered, 0, "a"),
            (MsgChannel::Ordered, 0, "a"), // 재전송 중복
            (MsgChannel::Ordered, 2, "c"),
        ])
        .await;
        assert_eq!(got, ["a", "b", "c"]);
    }

    #[tokio::test]
    async fn serve_delivers_reliable_unordered_on_arrival_once() {
        let got = deliver(&[
            (MsgChannel::Unordered, 1, "y"), // 0을 기다리지 않는다
            (MsgChannel::Unordered, 1, "y"), // 재전송 중복
            (MsgChannel::Unordered, 0, "x"),
            (MsgChannel::Ordered, 0, "o"), // msg_id는 채널마다 따로 센다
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
            "test",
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
            .send(Channel::Ordered, Bytes::from_static(b"hi"))
            .unwrap();
        assert!(matches!(
            recv_event(&mut server_events).await.unwrap(),
            Event::Message { payload, .. } if payload == "hi"
        ));
        server_tx
            .send(Channel::Ordered, Bytes::from_static(b"yo"))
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
    async fn connect_sends_what_the_app_queued_before_shutdown() {
        let (server_addr, mut server_events, _server_shutdown, _server_handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(20)).await;
        let client_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (client_events_tx, mut client_events) = mpsc::unbounded_channel();
        let (client_shutdown, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let client_handle = tokio::spawn(connect(
            client_sock,
            "test",
            server_addr,
            client_events_tx,
            async move {
                let _ = shutdown_rx.await;
            },
            Duration::from_secs(5),
            Duration::from_millis(20),
        ));
        let Some(Event::Connected { tx, .. }) = recv_event(&mut client_events).await else {
            panic!("expected Event::Connected");
        };
        expect_connected(&mut server_events).await;

        // 다음 tick을 기다리지 않고 바로 끝낸다.
        tx.send(Channel::Unordered, Bytes::from_static(b"bye"))
            .unwrap();
        let _ = client_shutdown.send(());
        client_handle.await.unwrap().unwrap();

        assert!(matches!(
            recv_event(&mut server_events).await.unwrap(),
            Event::Message { payload, .. } if payload == "bye"
        ));
        assert!(matches!(
            recv_event(&mut server_events).await.unwrap(),
            Event::Disconnected {
                reason: DisconnectReason::Remote,
                ..
            }
        ));
    }

    #[tokio::test]
    async fn message_event_carries_the_channel_it_was_sent_on() {
        let (server_addr, mut server_events, _server_shutdown, _server_handle) =
            spawn_serve(Duration::from_secs(5), Duration::from_millis(20)).await;
        let client_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (client_events_tx, mut client_events) = mpsc::unbounded_channel();
        tokio::spawn(connect(
            client_sock,
            "test",
            server_addr,
            client_events_tx,
            std::future::pending::<()>(),
            Duration::from_secs(5),
            Duration::from_millis(20),
        ));
        let Some(Event::Connected { tx, .. }) = recv_event(&mut client_events).await else {
            panic!("expected Event::Connected");
        };
        expect_connected(&mut server_events).await;

        let channels = [
            Channel::Ordered,
            Channel::Unordered,
            Channel::Unreliable,
            Channel::Large,
            Channel::Fragment,
        ];
        for channel in channels {
            tx.send(channel, Bytes::from(format!("{channel:?}")))
                .unwrap();
        }
        tx.flush().unwrap();

        // Large는 따로 tick을 돌아 다른 채널과 도착 순서가 정해지지 않는다.
        let mut got = std::collections::HashMap::new();
        while got.len() < channels.len() {
            let Some(Event::Message {
                channel, payload, ..
            }) = recv_event(&mut server_events).await
            else {
                panic!("expected Event::Message");
            };
            got.insert(channel, payload);
        }
        for channel in channels {
            assert_eq!(got[&channel], format!("{channel:?}"));
        }
    }

    #[tokio::test]
    async fn connect_resends_until_server_answers() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        server.connect(client.local_addr().unwrap()).await.unwrap();
        let (events_tx, mut events_rx) = mpsc::unbounded_channel();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(connect(
            client,
            "test",
            server.local_addr().unwrap(),
            events_tx,
            async move {
                let _ = shutdown_rx.await;
            },
            Duration::from_secs(5),
            Duration::from_millis(20),
        ));
        let wait = Duration::from_secs(1);

        // 첫 request에는 답하지 않는다. 같은 request가 다시 와야 challenge로 답한다.
        let Some((Packet::Control(request @ Control::Request { client_salt }), _)) =
            recv_packet(&server, wait, |_, _| true).await
        else {
            panic!("expected request");
        };
        recv_packet(&server, wait, |p, _| *p == Packet::Control(request))
            .await
            .expect("request not resent");
        let server_salt = 0x5a5a;
        server
            .send(
                &Control::Challenge {
                    client_salt,
                    server_salt,
                }
                .encode(),
            )
            .await
            .unwrap();

        // 첫 response에도 답하지 않는다. challenge 전에 보낸 request가 섞여 올 수 있어 response만 고른다.
        let response = Packet::Control(Control::Response {
            client_salt,
            server_salt,
        });
        recv_packet(&server, wait, |p, _| *p == response)
            .await
            .expect("no response after challenge");
        recv_packet(&server, wait, |p, _| *p == response)
            .await
            .expect("response not resent");
        server
            .send(
                &Control::Accept {
                    token: client_salt ^ server_salt,
                }
                .encode(),
            )
            .await
            .unwrap();

        expect_connected(&mut events_rx).await;

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn connect_sends_ack_from_receive_path_after_16_seq() {
        // tick이 테스트보다 길어, tick 전에 온 ack는 받는 경로에서 보낸 것이다.
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        server.connect(client.local_addr().unwrap()).await.unwrap();
        let (events_tx, mut events_rx) = mpsc::unbounded_channel();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(connect(
            client,
            "test",
            server.local_addr().unwrap(),
            events_tx,
            async move {
                let _ = shutdown_rx.await;
            },
            Duration::from_secs(10),
            Duration::from_secs(10),
        ));
        let wait = Duration::from_secs(1);

        // response는 다음 tick에 나가므로 기다리지 않고 challenge와 accept를 함께 보낸다.
        let Some((Packet::Control(Control::Request { client_salt }), _)) =
            recv_packet(&server, wait, |_, _| true).await
        else {
            panic!("expected request");
        };
        let server_salt = 0x5a5a;
        let token = client_salt ^ server_salt;
        for control in [
            Control::Challenge {
                client_salt,
                server_salt,
            },
            Control::Accept { token },
        ] {
            server.send(&control.encode()).await.unwrap();
        }
        expect_connected(&mut events_rx).await;

        for seq in 0..=16 {
            server.send(&data(token, seq, b"a")).await.unwrap();
        }
        recv_packet(
            &server,
            Duration::from_millis(200),
            |p, _| matches!(p, Packet::Data(h) if h.ack == 16 && h.ack_bits == 0xFFFF),
        )
        .await
        .expect("no ack before the next tick");

        let _ = shutdown_tx.send(());
        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn connect_times_out_without_accept() {
        let silent = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (events_tx, _events_rx) = mpsc::unbounded_channel();

        let err = connect(
            client_sock,
            "test",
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

    #[tokio::test]
    async fn connect_sends_disconnect_on_timeout() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        server.connect(client.local_addr().unwrap()).await.unwrap();
        let (events_tx, mut events_rx) = mpsc::unbounded_channel();
        let handle = tokio::spawn(connect(
            client,
            "test",
            server.local_addr().unwrap(),
            events_tx,
            std::future::pending::<()>(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        ));
        let wait = Duration::from_secs(1);

        let Some((Packet::Control(Control::Request { client_salt }), _)) =
            recv_packet(&server, wait, |_, _| true).await
        else {
            panic!("expected request");
        };
        let server_salt = 0x5a5a;
        let token = client_salt ^ server_salt;
        for control in [
            Control::Challenge {
                client_salt,
                server_salt,
            },
            Control::Accept { token },
        ] {
            server.send(&control.encode()).await.unwrap();
        }
        expect_connected(&mut events_rx).await;

        // 서버가 더 답하지 않으면 클라이언트는 Timeout으로 끝나면서 disconnect를 보낸다.
        let disconnect = Packet::Control(Control::Disconnect { token });
        recv_packet(&server, wait, |p, _| *p == disconnect)
            .await
            .expect("no disconnect on timeout");
        assert!(matches!(
            recv_event(&mut events_rx).await.unwrap(),
            Event::Disconnected {
                reason: DisconnectReason::Timeout,
                ..
            }
        ));
        handle.await.unwrap().unwrap();
    }

    /// 묶음이 sendmmsg 한 번의 상한(64)을 넘고 중간에 보낼 수 없는 datagram이 있어도,
    /// 그 datagram만 빠지고 나머지는 받는 쪽마다 보낸 차례대로 간다.
    #[tokio::test]
    async fn send_batch_skips_a_failed_datagram_and_sends_the_rest() {
        let socket = Socket::new(UdpSocket::bind("127.0.0.1:0").await.unwrap(), "test");
        let a = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let b = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (a_addr, b_addr) = (a.local_addr().unwrap(), b.local_addr().unwrap());
        // IPv4 소켓은 IPv6 주소로 보낼 수 없다. 두 번째 sendmmsg 묶음의 가운데에 둔다.
        let unsendable: SocketAddr = "[::1]:9".parse().unwrap();
        let to = |i: u8| match i {
            70 => unsendable,
            _ if i.is_multiple_of(2) => a_addr,
            _ => b_addr,
        };
        let mut out: Vec<_> = (0..150u8).map(|i| (to(i), Bytes::from(vec![i]))).collect();
        socket.send_batch(&mut out).await;
        assert!(out.is_empty());

        let received = |socket: UdpSocket, count: usize| async move {
            let mut got = Vec::new();
            let mut buf = [0; 8];
            for _ in 0..count {
                let len = tokio::time::timeout(Duration::from_secs(1), socket.recv(&mut buf))
                    .await
                    .unwrap()
                    .unwrap();
                got.extend_from_slice(&buf[..len]);
            }
            got
        };
        let evens: Vec<u8> = (0..150).step_by(2).filter(|&i| i != 70).collect();
        let odds: Vec<u8> = (1..150).step_by(2).collect();
        assert_eq!(received(a, evens.len()).await, evens);
        assert_eq!(received(b, odds.len()).await, odds);
    }
}
