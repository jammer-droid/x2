use std::time::Duration;

pub mod config;
pub mod error;
pub mod ffi;
pub mod log;
pub mod net;
pub mod util;
pub mod visualizer;
pub mod world;

/// sim tick의 길이. hub와 node가 같은 값을 써야 tick 번호가 hub 시각 ÷ `SIM_TICK`으로 맞는다.
pub const SIM_TICK: Duration = Duration::from_millis(50);

/// tools/protogen이 생성한다. 손으로 고치지 않는다.
pub mod proto {
    include!("proto/x2.rs");
    include!("proto/x2.heads.rs");

    pub mod visualizer {
        include!("proto/x2.visualizer.rs");
    }

    #[cfg(test)]
    mod tests {
        use super::packet::Body;
        use super::visualizer::Ball;
        use super::*;
        use bytes::{BufMut, Bytes, BytesMut};
        use prost::Message;

        fn packet(body: Body) -> Vec<u8> {
            Packet { body: Some(body) }.encode_to_vec()
        }

        /// 머리 뒤에 payload를 이어 붙인 Packet 바이트
        fn joined(head: impl FnOnce(&mut BytesMut), payload: &[u8]) -> Vec<u8> {
            let mut buf = BytesMut::new();
            head(&mut buf);
            buf.put_slice(payload);
            buf.to_vec()
        }

        #[test]
        fn update_head_then_state_is_the_encoded_packet() {
            let ball = Bytes::from(Ball { vx: 1.5, vy: -2.0 }.encode_to_vec());
            let zero_ball = Bytes::from(Ball { vx: 0.0, vy: 0.0 }.encode_to_vec());
            for (id, tick, x, y, state) in [
                (3, 7, 10.0, 20.0, ball.clone()),
                (0, 0, 0.0, 20.0, ball),
                (5, 9, 1.0, 0.0, zero_ball),
            ] {
                let u = Update {
                    id,
                    tick,
                    x,
                    y,
                    state: state.clone(),
                };
                let head = Update {
                    state: Bytes::new(),
                    ..u.clone()
                };
                assert_eq!(
                    joined(|b| head.encode_head(state.len(), b), &state),
                    packet(Body::Update(u))
                );
            }
        }

        #[test]
        fn from_client_head_then_payload_is_the_encoded_packet() {
            for (client, payload) in [
                (2, Bytes::from_static(b"spawn")),
                (0, Bytes::from_static(b"spawn")),
                (4, Bytes::new()),
            ] {
                let m = FromClient {
                    client,
                    payload: payload.clone(),
                };
                let head = FromClient {
                    client,
                    payload: Bytes::new(),
                };
                assert_eq!(
                    joined(|b| head.encode_head(payload.len(), b), &payload),
                    packet(Body::FromClient(m))
                );
            }
        }

        #[test]
        fn to_client_head_then_payload_is_the_encoded_packet() {
            for (client, payload) in [
                (2, Bytes::from_static(b"spawned")),
                (0, Bytes::from_static(b"spawned")),
                (4, Bytes::new()),
            ] {
                let m = ToClient {
                    client,
                    payload: payload.clone(),
                };
                let head = ToClient {
                    client,
                    payload: Bytes::new(),
                };
                assert_eq!(
                    joined(|b| head.encode_head(payload.len(), b), &payload),
                    packet(Body::ToClient(m))
                );
            }
        }

        /// 구역 번호가 Update보다 앞에 와 바이트가 다르므로, 풀어서 같은 메시지인지 본다.
        #[test]
        fn entity_state_head_then_update_decodes_to_the_same_packet() {
            let state = Bytes::from(Ball { vx: 1.5, vy: -2.0 }.encode_to_vec());
            let moved = Update {
                id: 3,
                tick: 7,
                x: 10.0,
                y: 20.0,
                state,
            };
            for (zone, update) in [(1, moved.clone()), (0, moved), (2, Update::default())] {
                let payload = update.encode_to_vec();
                let head = EntityState { update: None, zone };
                let bytes = joined(|b| head.encode_head(payload.len(), b), &payload);
                let want = Packet {
                    body: Some(Body::EntityState(EntityState {
                        update: Some(update),
                        zone,
                    })),
                };
                assert_eq!(Packet::decode(bytes.as_slice()).unwrap(), want);
            }
        }
    }
}
