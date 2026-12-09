//! gw 연결 하나의 클라이언트 쪽. 호출자의 Tokio 런타임에서 네트워크와 hub 시계를 돌린다.
use std::{
    net::SocketAddr,
    sync::{Arc, OnceLock},
    time::Duration,
};

use bytes::Bytes;
use prost::Message;
use tokio::{
    net::UdpSocket,
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
    time::{Instant, sleep_until},
};

use crate::{
    SIM_TICK,
    clock::{Clock, Sample, micros},
    error::{Error, Result},
    net::{Channel, Event, PeerSender, udp},
    proto::{EntityMessage, Input, Packet, Spawn, Update, packet::Body},
};

pub struct HubClock {
    pub tick: u64,
    pub progress: f32,
    pub input_tick: u64,
}

/// 보낸 입력의 tick 범위(양 끝 포함). 쉬는 frame에는 first > last다.
pub struct InputFrame {
    pub first: u64,
    pub last: u64,
    pub progress: f32,
}

/// gw가 보내는 단일 body Packet에서 EntityState(tag 2)의 key만 본다.
pub fn is_entity_state(packet: &[u8]) -> bool {
    packet.first() == Some(&(2 << 3 | 2))
}

/// hub가 붙인 EntityState 머리와 Update의 첫 필드(id)만 보고, 자기 Update만 푼다.
pub fn player_update(packet: Bytes, player: u32) -> Option<Update> {
    use prost::encoding::decode_varint;

    let mut state = packet.strip_prefix(&[2 << 3 | 2])?;
    let len = decode_varint(&mut state).ok()? as usize;
    let mut state = state.get(..len)?;
    if let Some(mut zone) = state.strip_prefix(&[2 << 3]) {
        decode_varint(&mut zone).ok()?;
        state = zone;
    }
    let mut update = state.strip_prefix(&[1 << 3 | 2])?;
    let len = decode_varint(&mut update).ok()? as usize;
    let update = update.get(..len)?;
    let id = match update.strip_prefix(&[1 << 3]) {
        Some(mut value) => decode_varint(&mut value).ok()?,
        None => 0, // proto3은 기본값인 id를 쓰지 않는다.
    };
    if id != u64::from(player) {
        return None;
    }
    Update::decode(packet.slice_ref(update)).ok()
}

struct Received {
    payload: Bytes,
    spawned: Option<u32>,
}

pub struct Session {
    gw: Arc<OnceLock<PeerSender>>,
    events: mpsc::UnboundedReceiver<Received>,
    start: Instant,
    sample: watch::Receiver<Option<Sample>>,
    player: Option<u32>,
    inputs: Inputs,
    stop: oneshot::Sender<()>,
    conn: JoinHandle<Result<()>>,
}

impl Session {
    /// 소켓을 열고 바로 돌아온다. 핸드셰이크와 시계 맞추기는 뒤에서 이어진다.
    pub async fn connect(addr: SocketAddr) -> Result<Self> {
        let socket = UdpSocket::bind("0.0.0.0:0").await?;
        let (tx, mut net) = mpsc::unbounded_channel();
        let (out, events) = mpsc::unbounded_channel();
        let (synced, sample) = watch::channel(None);
        let (stop, stopped) = oneshot::channel::<()>();
        let start = Instant::now();
        let conn = tokio::spawn(udp::connect(
            socket,
            "gw",
            addr,
            tx,
            stopped,
            Duration::from_secs(10),
            Duration::from_millis(50),
        ));
        let gw = Arc::new(OnceLock::new());
        let sender = gw.clone();
        tokio::spawn(async move {
            let Some(Event::Connected { tx, .. }) = net.recv().await else {
                return;
            };
            let gw = sender.get_or_init(|| tx);
            let mut clock = Clock::new(gw, start);
            loop {
                tokio::select! {
                    event = net.recv() => match event {
                        Some(Event::Message { payload, .. }) => {
                            let body = if is_entity_state(&payload) {
                                None
                            } else {
                                Packet::decode(payload.clone()).ok().and_then(|p| p.body)
                            };
                            let spawned = match body {
                                Some(Body::TimeSyncReply(reply)) => { clock.reply(reply); continue; }
                                Some(Body::Spawned(s)) => Some(s.id),
                                _ => None,
                            };
                            if out.send(Received { payload, spawned }).is_err() { return; }
                        }
                        Some(Event::LargeAcked { .. }) => (),
                        _ => return,
                    },
                    _ = sleep_until(clock.due()) => { synced.send_replace(clock.close(gw)); }
                }
            }
        });
        Ok(Self {
            gw,
            events,
            start,
            sample,
            player: None,
            inputs: Inputs::default(),
            stop,
            conn,
        })
    }

    pub fn clock(&self) -> Option<HubClock> {
        let s = (*self.sample.borrow())?;
        let now = (micros(self.start) as i64 + s.offset).max(0) as u64;
        let us = SIM_TICK.as_micros() as u64;
        let tick = now / us;
        Some(HubClock {
            tick,
            progress: (now % us) as f32 / us as f32,
            input_tick: tick + 1 + s.rtt.div_ceil(2 * us),
        })
    }

    pub fn player_id(&self) -> Option<u32> {
        self.player
    }

    fn received(&mut self, msg: Received) -> Bytes {
        self.player = self.player.or(msg.spawned);
        msg.payload
    }

    pub async fn recv(&mut self) -> Result<Bytes> {
        let msg = self.events.recv().await.ok_or(Error::Closed)?;
        Ok(self.received(msg))
    }

    pub fn poll(&mut self) -> Result<Option<Bytes>> {
        match self.events.try_recv() {
            Ok(msg) => Ok(Some(self.received(msg))),
            Err(mpsc::error::TryRecvError::Empty) => Ok(None),
            Err(mpsc::error::TryRecvError::Disconnected) => Err(Error::Closed),
        }
    }

    fn send(gw: &OnceLock<PeerSender>, channel: Channel, body: Body) -> Result<()> {
        gw.get()
            .ok_or(Error::Closed)?
            .send_now(channel, Packet { body: Some(body) }.encode_to_vec().into())
    }

    pub fn spawn(&self, nickname: String, x: f32, y: f32, content: Bytes) -> Result<()> {
        Self::send(
            &self.gw,
            Channel::Ordered,
            Body::Spawn(Spawn {
                nickname,
                x,
                y,
                content,
                ..Default::default()
            }),
        )
    }

    pub fn message(&self, id: u32, content: Bytes) -> Result<()> {
        Self::send(
            &self.gw,
            Channel::Unordered,
            Body::EntityMessage(EntityMessage {
                id,
                content,
                ..Default::default()
            }),
        )
    }

    /// 현재 누른 입력을 새 로직 tick마다 보낸다. 첫 상태·되살아나기 뒤에는 restart, 예측 기록(64 tick)보다 오래 멈췄으면 건너뛴다.
    pub fn input(&mut self, content: &[u8], restart: bool) -> Result<Option<InputFrame>> {
        let (Some(clock), Some(id)) = (self.clock(), self.player) else {
            return Ok(None);
        };
        let gw = &self.gw;
        self.inputs
            .advance(clock, id, content, restart, |input| {
                Self::send(gw, Channel::Unreliable, Body::Input(input))
            })
            .map(Some)
    }

    pub async fn close(self) -> Result<()> {
        let _ = self.stop.send(());
        self.conn.await.expect("udp::connect panicked")
    }
}

#[derive(Default)]
struct Inputs {
    last: Option<u64>,
    ran_at: u64,
    // 직전 두 tick. 이번 tick의 내용을 붙이면 오래된 것부터 최대 셋이다.
    previous: [Option<Bytes>; 2],
}

impl Inputs {
    fn advance(
        &mut self,
        clock: HubClock,
        id: u32,
        content: &[u8],
        restart: bool,
        mut send: impl FnMut(Input) -> Result<()>,
    ) -> Result<InputFrame> {
        let target = clock.input_tick;
        let first = match self.last {
            Some(last) if !restart && target <= last + 64 => last + 1,
            _ => {
                self.previous = [None, None];
                target
            }
        };
        if first <= target {
            let content = Bytes::copy_from_slice(content);
            for tick in first..=target {
                let mut contents = Vec::with_capacity(3);
                contents.extend(self.previous.iter().flatten().cloned());
                contents.push(content.clone());
                send(Input { id, tick, contents })?;
                self.previous[0] = self.previous[1].replace(content.clone());
                self.last = Some(tick);
            }
            self.ran_at = clock.tick;
        }
        Ok(InputFrame {
            first,
            last: self.last.unwrap(),
            progress: if self.ran_at == clock.tick {
                clock.progress
            } else {
                1.
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_update_follows_its_id_across_zone_changes() {
        use crate::proto::{EntityState, Update};
        use bytes::BytesMut;

        let update = Update {
            id: 300,
            tick: 7,
            x: 12.,
            y: 15.,
            ..Default::default()
        };
        for zone in [0, 3] {
            let mut packet = BytesMut::new();
            EntityState { update: None, zone }.encode_head(update.encoded_len(), &mut packet);
            update.encode(&mut packet).unwrap();
            let packet = packet.freeze();
            assert_eq!(player_update(packet.clone(), 44), None);
            assert_eq!(player_update(packet, 300), Some(update.clone()));
        }
    }

    #[test]
    fn fast_path_reads_prost_encoded_entity_states() {
        for id in [0, 300] {
            let update = Update {
                id,
                tick: 42,
                ..Default::default()
            };
            let packet = Packet {
                body: Some(Body::EntityState(crate::proto::EntityState {
                    zone: 700,
                    update: Some(update.clone()),
                })),
            };
            let bytes = Bytes::from(packet.encode_to_vec());
            assert!(is_entity_state(&bytes));
            assert_eq!(player_update(bytes.clone(), id + 1), None);
            assert_eq!(player_update(bytes, id), Some(update));
        }
    }

    #[test]
    fn missing_ticks_carry_recent_inputs_but_a_long_pause_starts_a_fresh_bundle() {
        let mut inputs = Inputs::default();
        let mut packets = Vec::new();
        let mut run = |tick, byte| {
            inputs
                .advance(
                    HubClock {
                        tick,
                        progress: 0.5,
                        input_tick: tick + 2,
                    },
                    7,
                    &[byte],
                    false,
                    |input| {
                        packets.push((
                            input.id,
                            input.tick,
                            input.contents.iter().map(|s| s[0]).collect::<Vec<_>>(),
                        ));
                        Ok(())
                    },
                )
                .unwrap();
        };
        run(10, 1);
        run(10, 9); // 같은 tick 안의 키 변화는 다음 로직 tick 전에는 보내지 않는다.
        run(12, 2);
        run(13, 3);
        run(110, 4);
        assert_eq!(
            packets,
            [
                (7, 12, vec![1]),
                (7, 13, vec![1, 2]),
                (7, 14, vec![1, 2, 2]),
                (7, 15, vec![2, 2, 3]),
                (7, 112, vec![4])
            ]
        );
    }
}
