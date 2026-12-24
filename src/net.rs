pub mod tcp;
pub mod udp;

use std::net::SocketAddr;
use std::sync::Arc;

use crate::error::{Error, Result};
use bytes::Bytes;
use tokio::sync::mpsc;

/// UDP 패킷 1200 - crc32 4 - 패킷 헤더 17 - 메시지 헤더 3 - msg_id 2
pub const MAX_MESSAGE_LEN: usize = 1174;
/// Large 채널 메시지의 최대 크기. TCP frame 상한(MAX_FRAME_LEN)과 같다.
/// 1MiB는 rnet의 길이 접두 frame에서 온 방어값이다. 길이 헤더에 u32::MAX가 와도 그만큼 잡지 않으려고 넣었고,
/// 메시지 크기 요구에서 나온 값이 아니다.
pub const MAX_LARGE_LEN: usize = 1024 * 1024;
/// Fragment 채널 메시지의 최대 크기. UDP는 조각 4개(udp::packet::MAX_FRAGMENTS)로 나눠 보낸다.
pub const MAX_FRAGMENT_LEN: usize = 4 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisconnectReason {
    Remote,
    Timeout,
    RetriesExceeded,
    Replaced,
    Shutdown,
    Error,
}

impl DisconnectReason {
    /// 지표의 `reason` 라벨 값. variant 이름이다.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Remote => "Remote",
            Self::Timeout => "Timeout",
            Self::RetriesExceeded => "RetriesExceeded",
            Self::Replaced => "Replaced",
            Self::Shutdown => "Shutdown",
            Self::Error => "Error",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PeerId {
    Tcp(SocketAddr),
    Udp(SocketAddr),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    /// 신뢰 + 순서 (rnet u6-ordered)
    Ordered,
    /// 신뢰 + 순서 없음 (rnet u5-reliable)
    Unordered,
    /// 비신뢰, 받은 대로 바로 올림
    Unreliable,
    /// 신뢰 + 순서, MAX_LARGE_LEN까지. UDP는 슬라이스로 나눠 보낸다.
    /// 드문 대량 전송용이다. 다른 채널과 tick·송신 예산을 따로 써서 보내는 동안 다른 채널을 늦추지 않고,
    /// 큰 메시지 여러 개는 하나씩 나간다.
    Large,
    /// 비신뢰, MAX_FRAGMENT_LEN까지. UDP는 조각으로 나눠 보내고, 조각 하나만 잃어도 메시지를 버린다.
    /// 나눠 쓸 수 있는 데이터는 Unreliable 메시지 여러 개로 보내는 편이 낫다. Fragment는 한 패킷을 넘고,
    /// 나눠서는 쓸 수 없고, 다음 것이 덮어쓰는 데이터(통째로 델타 압축한 스냅샷 같은 것)를 위한 것이다.
    /// 받는 쪽은 최신 메시지 하나만 모으고, 늦게 온 옛 메시지는 버린다.
    Fragment,
}

impl Channel {
    /// 지표의 `channel` 라벨 값. variant 이름이다.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ordered => "Ordered",
            Self::Unordered => "Unordered",
            Self::Unreliable => "Unreliable",
            Self::Large => "Large",
            Self::Fragment => "Fragment",
        }
    }
}

pub enum Event {
    Connected {
        peer: PeerId,
        tx: PeerSender,
    },
    /// channel은 보낸 쪽이 고른 채널이다. TCP는 채널을 싣지 않아 언제나 Ordered다.
    Message {
        peer: PeerId,
        channel: Channel,
        payload: Bytes,
    },
    /// 이 peer에 Large로 보낸 메시지 하나를 상대가 모두 받았다. 보낸 순서대로 온다.
    /// UDP만 보낸다. TCP는 상대가 받았는지 알 수 없다.
    LargeAcked {
        peer: PeerId,
    },
    Disconnected {
        peer: PeerId,
        reason: DisconnectReason,
    },
}

#[derive(Clone)]
pub struct PeerSender(Route);

#[derive(Clone)]
enum Route {
    Tcp(mpsc::UnboundedSender<Bytes>),
    Udp {
        addr: SocketAddr,
        token: u64,
        tx: mpsc::UnboundedSender<(SocketAddr, u64, udp::Out)>,
    },
}

impl PeerSender {
    pub(crate) fn tcp(tx: mpsc::UnboundedSender<Bytes>) -> Self {
        Self(Route::Tcp(tx))
    }

    pub(crate) fn udp(
        addr: SocketAddr,
        token: u64,
        tx: mpsc::UnboundedSender<(SocketAddr, u64, udp::Out)>,
    ) -> Self {
        Self(Route::Udp { addr, token, tx })
    }

    /// 크기 상한은 채널이 정한다. TCP는 channel을 무시하지만 같은 상한으로 검사한다 (docs/specs/networking/transport.md).
    pub fn send(&self, channel: Channel, payload: Bytes) -> Result<()> {
        self.push(channel, Bytes::new(), payload, false)
    }

    /// send와 같되 엔벨로프의 머리와 payload를 따로 받아, 받는 쪽에는 둘을 이어 붙인 메시지 하나로 간다.
    /// UDP Data 채널은 패킷을 조립할 때 둘을 차례로 써서, 받은 payload를 엔벨로프에 다시 쓰지 않는다.
    /// 크기 상한은 둘의 합으로 검사한다.
    pub fn send_with_head(&self, channel: Channel, head: Bytes, payload: Bytes) -> Result<()> {
        self.push(channel, head, payload, false)
    }

    /// send와 flush를 net에 한 번에 넘긴다. 여러 메시지를 한 패킷에 묶으려면 send 뒤에 flush를 부른다.
    pub fn send_now(&self, channel: Channel, payload: Bytes) -> Result<()> {
        self.push(channel, Bytes::new(), payload, true)
    }

    /// 메시지 여러 개를 net에 한 번에 넘긴다. 같은 묶음을 여러 peer에 보낼 때 묶음을 한 번 만들어 peer마다 넘긴다.
    /// 메시지 하나라도 상한을 넘으면 아무것도 넘기지 않는다.
    pub fn send_many(&self, msgs: Arc<[(Channel, Bytes)]>) -> Result<()> {
        if msgs
            .iter()
            .any(|(channel, payload)| payload.len() > max_len(*channel))
        {
            return Err(Error::TooLarge);
        }
        let sent = match &self.0 {
            Route::Tcp(tx) => msgs
                .iter()
                .all(|(_, payload)| tx.send(payload.clone()).is_ok()),
            Route::Udp { addr, token, tx } => {
                tx.send((*addr, *token, udp::Out::SendMany(msgs))).is_ok()
            }
        };
        if sent { Ok(()) } else { Err(Error::Closed) }
    }

    fn push(&self, channel: Channel, head: Bytes, payload: Bytes, flush: bool) -> Result<()> {
        if head.len() + payload.len() > max_len(channel) {
            return Err(Error::TooLarge);
        }
        let sent = match &self.0 {
            Route::Tcp(tx) => tx.send(joined(head, payload)).is_ok(),
            Route::Udp { addr, token, tx } => tx
                .send((
                    *addr,
                    *token,
                    udp::Out::Send {
                        channel,
                        head,
                        payload,
                        flush,
                    },
                ))
                .is_ok(),
        };
        if sent { Ok(()) } else { Err(Error::Closed) }
    }

    /// 지금까지 send한 메시지를 net tick을 기다리지 않고 보낸다. 앱은 sim tick이나 이벤트 묶음을 마치며 부른다.
    /// UDP는 그 사이에 쌓인 메시지를 패킷으로 묶어 보낸다. Data 채널이나 Fragment에 쌓인 것이 없으면 아무것도 보내지 않아,
    /// 앱은 누구에게 보냈는지 기억하지 않고 모든 peer에 부른다. TCP는 send가 바로 쓰므로 할 일이 없다.
    pub fn flush(&self) -> Result<()> {
        let sent = match &self.0 {
            Route::Tcp(_) => true,
            Route::Udp { addr, token, tx } => tx.send((*addr, *token, udp::Out::Flush)).is_ok(),
        };
        if sent { Ok(()) } else { Err(Error::Closed) }
    }
}

/// 채널이 정하는 메시지 크기 상한.
fn max_len(channel: Channel) -> usize {
    match channel {
        Channel::Ordered | Channel::Unordered | Channel::Unreliable => MAX_MESSAGE_LEN,
        Channel::Large => MAX_LARGE_LEN,
        Channel::Fragment => MAX_FRAGMENT_LEN,
    }
}

/// 머리가 있으면 payload를 이어 붙여 하나로 만든다. 메시지를 한 덩어리로만 보내는 TCP와 UDP의 Large, Fragment가 쓴다.
/// 머리는 게임 경로의 Data 채널 메시지에만 붙어 이 복사는 드물다.
fn joined(head: Bytes, payload: Bytes) -> Bytes {
    if head.is_empty() {
        return payload;
    }
    Bytes::from([&head[..], &payload[..]].concat())
}

/// 앱이 한 번 깨어나 처리하는 이벤트 수의 상한. 한 흐름에 이벤트가 몰려도 flush가 끝없이 미뤄지지 않는다.
/// UDP 패킷 하나에 실리는 메시지 수의 상한(393)보다 커야 패킷 하나의 묶음이 두 번의 flush로 갈리지 않는다.
pub const MAX_EVENT_BATCH: usize = 1024;

/// first와 그 뒤로 rx에 쌓여 있는 항목을 MAX_EVENT_BATCH개까지 꺼낸다. 앱의 이벤트와 serve의 송신 항목이 쓴다.
pub fn batch<T>(first: T, rx: &mut mpsc::UnboundedReceiver<T>) -> impl Iterator<Item = T> {
    std::iter::once(first)
        .chain(std::iter::from_fn(|| rx.try_recv().ok()))
        .take(MAX_EVENT_BATCH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc::error::TryRecvError;

    const LIMITS: [(Channel, usize); 3] = [
        (Channel::Ordered, MAX_MESSAGE_LEN),
        (Channel::Large, MAX_LARGE_LEN),
        (Channel::Fragment, MAX_FRAGMENT_LEN),
    ];

    #[test]
    fn send_accepts_channel_max() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let tx = PeerSender::tcp(tx);

        for (channel, max) in LIMITS {
            tx.send(channel, Bytes::from(vec![0u8; max])).unwrap();
            assert_eq!(rx.try_recv().unwrap().len(), max);
        }
    }

    #[test]
    fn send_rejects_over_channel_max_without_queueing() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let tx = PeerSender::tcp(tx);

        for (channel, max) in LIMITS {
            let res = tx.send(channel, Bytes::from(vec![0u8; max + 1]));
            assert!(matches!(res, Err(Error::TooLarge)));
            assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
        }
    }
}
