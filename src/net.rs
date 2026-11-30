pub mod tcp;
pub mod udp;

use std::net::SocketAddr;

use crate::error::{Error, Result};
use bytes::Bytes;
use tokio::sync::mpsc;

/// UDP 패킷 1200 - crc32 4 - 패킷 헤더 17 - 메시지 헤더 3 - msg_id 2
pub const MAX_MESSAGE_LEN: usize = 1174;
/// Large 채널 메시지의 최대 크기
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
    Large,
    /// 비신뢰, MAX_FRAGMENT_LEN까지. UDP는 조각으로 나눠 보내고, 조각 하나만 잃어도 메시지를 버린다.
    Fragment,
}

pub enum Event {
    Connected {
        peer: PeerId,
        tx: PeerSender,
    },
    Message {
        peer: PeerId,
        payload: Bytes,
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

    /// 크기 상한은 채널이 정한다. TCP는 channel을 무시하지만 같은 상한으로 검사한다 (ADR 0002).
    pub fn send(&self, channel: Channel, payload: Bytes) -> Result<()> {
        let max = match channel {
            Channel::Ordered | Channel::Unordered | Channel::Unreliable => MAX_MESSAGE_LEN,
            Channel::Large => MAX_LARGE_LEN,
            Channel::Fragment => MAX_FRAGMENT_LEN,
        };
        if payload.len() > max {
            return Err(Error::TooLarge);
        }
        let sent = match &self.0 {
            Route::Tcp(tx) => tx.send(payload).is_ok(),
            Route::Udp { addr, token, tx } => tx.send((*addr, *token, udp::Out::Send(channel, payload))).is_ok(),
        };
        if sent { Ok(()) } else { Err(Error::Closed) }
    }

    /// 지금까지 send한 메시지를 net tick을 기다리지 않고 보낸다. 앱은 tick을 마치며 부른다.
    /// UDP는 그 사이에 쌓인 메시지를 패킷으로 묶어 보내고, TCP는 send가 바로 쓰므로 할 일이 없다.
    pub fn flush(&self) -> Result<()> {
        let sent = match &self.0 {
            Route::Tcp(_) => true,
            Route::Udp { addr, token, tx } => tx.send((*addr, *token, udp::Out::Flush)).is_ok(),
        };
        if sent { Ok(()) } else { Err(Error::Closed) }
    }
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
