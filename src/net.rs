pub mod tcp;
pub mod udp;

use std::net::SocketAddr;

use crate::error::{Error, Result};
use bytes::Bytes;
use tokio::sync::mpsc;

/// UDP 패킷 1200 - crc32 4 - 패킷 헤더 17 - 메시지 헤더 3 - msg_id 2
pub const MAX_MESSAGE_LEN: usize = 1174;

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
        tx: mpsc::UnboundedSender<(SocketAddr, u64, Channel, Bytes)>,
    },
}

impl PeerSender {
    pub(crate) fn tcp(tx: mpsc::UnboundedSender<Bytes>) -> Self {
        Self(Route::Tcp(tx))
    }

    pub(crate) fn udp(
        addr: SocketAddr,
        token: u64,
        tx: mpsc::UnboundedSender<(SocketAddr, u64, Channel, Bytes)>,
    ) -> Self {
        Self(Route::Udp { addr, token, tx })
    }

    /// TCP는 channel을 무시한다 (ADR 0002).
    pub fn send(&self, channel: Channel, payload: Bytes) -> Result<()> {
        if payload.len() > MAX_MESSAGE_LEN {
            return Err(Error::TooLarge);
        }
        let sent = match &self.0 {
            Route::Tcp(tx) => tx.send(payload).is_ok(),
            Route::Udp { addr, token, tx } => tx.send((*addr, *token, channel, payload)).is_ok(),
        };
        if sent { Ok(()) } else { Err(Error::Closed) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc::error::TryRecvError;

    #[test]
    fn send_accepts_max_message_len() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let tx = PeerSender::tcp(tx);

        tx.send(Channel::Ordered, Bytes::from(vec![0u8; MAX_MESSAGE_LEN]))
            .unwrap();

        assert_eq!(rx.try_recv().unwrap().len(), MAX_MESSAGE_LEN);
    }

    #[test]
    fn send_rejects_over_max_without_queueing() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let tx = PeerSender::tcp(tx);

        let res = tx.send(
            Channel::Ordered,
            Bytes::from(vec![0u8; MAX_MESSAGE_LEN + 1]),
        );

        assert!(matches!(res, Err(Error::TooLarge)));
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }
}
