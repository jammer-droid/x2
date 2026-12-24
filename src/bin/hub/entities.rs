use std::collections::HashMap;
use std::vec::Drain;

use bytes::{Bytes, BytesMut};
use metrics::{Counter, counter};
use prost::Message;
use tracing::{debug, info, warn};
use x2::net::{Channel, PeerId};
use x2::proto::packet::Body;
use x2::proto::{
    Despawn, EntityMessage, EntityState, Packet, Spawn, Spawned, ToClient, ToClients, Update,
};
use x2::world::Grid;

use crate::zones::{Zone, Zones};

// hub의 현재 tick보다 이만큼까지 앞선 Update는 받는다. 조금 앞선 node의 tick N은 hub tick N−1에 도착하므로 1은 있어야 하고,
// 동기화가 내는 앞섬(최악 20ms 안팎)은 1 tick 안이다. 1을 여유로 더했다.
const MAX_LEAD_TICKS: u64 = 2;
// EntityState와 ToClients의 머리를 쓰는 버퍼 덩어리. node가 Update를 쓰는 버퍼와 같은 크기다.
const HEAD_BUF: usize = 64 * 1024;

/// entity table의 한 칸: 최신 상태, spawn한 클라이언트(gw, gw가 매긴 클라이언트 번호). spawn 목록의 entity는 클라이언트가 없다.
struct Entity {
    update: Update,
    client: Option<(PeerId, u32)>,
    nickname: String,
}

/// 쥐고 있는 spawn 요청: 요청한 클라이언트(gw, gw가 매긴 클라이언트 번호)와 위치와 게임이 정한 내용. spawn 목록의 요청은 클라이언트가 없다.
struct SpawnRequest {
    pub client: Option<(PeerId, u32)>,
    pub x: f32,
    pub y: f32,
    pub content: Bytes,
    pub nickname: String,
}

#[derive(Debug, PartialEq)]
pub enum To {
    Node(PeerId),
    Gw(PeerId),
    /// 모든 운영자. 관측용 Unity가 월드 전체를 그리도록 모든 EntityState를 보낸다(docs/specs/world/interest.md).
    Operators,
    /// 모든 node와 gw와 운영자. Despawn을 보낸다.
    All,
}

/// 보낼 것 하나: head 뒤에 body를 이어 to에 channel로 보낸다.
pub struct Out {
    pub to: To,
    pub channel: Channel,
    pub head: Bytes,
    pub body: Bytes,
}

impl Out {
    fn despawn(body: Bytes) -> Self {
        Self {
            to: To::All,
            channel: Channel::Ordered,
            head: Bytes::new(),
            body,
        }
    }
}

/// id만 실은 Despawn Packet 바이트
fn despawn_packet(id: u32) -> Bytes {
    Packet {
        body: Some(Body::Despawn(Despawn {
            id,
            messages: Vec::new(),
        })),
    }
    .encode_to_vec()
    .into()
}

/// 이유 하나로 버린 Update의 counter와 그 `reason` 라벨 값. 라벨 값은 로그에도 쓴다.
struct Dropped {
    reason: &'static str,
    counter: Counter,
}

impl Dropped {
    fn new(reason: &'static str) -> Self {
        Self {
            reason,
            counter: counter!("updates_dropped_total", "reason" => reason),
        }
    }
}

/// 필드 하나만 든 `Packet` 바이트에서 `Packet` 머리(그 필드의 key와 길이)를 뗀 나머지, 곧 body 메시지의 바이트.
/// 길이가 나머지 전부와 맞지 않으면(다른 필드가 더 있으면) None이다.
fn body_of(mut packet: Bytes) -> Option<Bytes> {
    prost::encoding::decode_key(&mut packet).ok()?;
    let len = prost::encoding::decode_varint(&mut packet).ok()?;
    (len == packet.len() as u64).then_some(packet)
}

/// entity table과 쥐고 있는 spawn 요청. 소켓과 시계 없이 요청을 받아 보낼 것을 돌려준다.
pub struct Entities {
    entities: HashMap<u32, Entity>, // entity id → Entity
    nicknames: HashMap<String, Option<(PeerId, u32)>>, // 쥔 요청도 포함한다.
    next_id: u32,                   // 다음 spawn에 매길 entity id
    held: Vec<SpawnRequest>,        // 소유 node가 없는 구역으로 온 spawn 요청. 온 순서대로다.
    out: Vec<Out>,                  // 돌려줄 보낼 것. 요청마다 비우고 다시 쓴다.
    // EntityState의 머리를 앞에서부터 잘라 쓴다. 잘라 준 Bytes가 모두 drop되면 같은 메모리를 처음부터 다시 쓴다.
    heads: BytesMut,
    receivers: Vec<PeerId>, // Update 하나의 새 위치를 받을 node. Update마다 비우고 다시 쓴다.
    interest: f32,          // 관심 범위의 절반 폭(docs/specs/world/interest.md)
    // 클라이언트 → 그 플레이어의 id. 클라이언트가 처음 spawn한 entity다. 플레이어가 스스로 despawn해도 클라이언트가 떠날 때까지 남겨, 다음 spawn이 플레이어가 되지 않게 한다.
    players: HashMap<(PeerId, u32), u32>,
    // 플레이어의 위치와 클라이언트를 담은 격자 칸 색인. hub tick indexed에 entity table의 최신 위치로 만들었다. None이면 다음 Update가 다시 만든다.
    index: Grid<(f32, f32, (PeerId, u32))>,
    indexed: Option<u64>,
    clients: Vec<(PeerId, u32)>, // Update 하나의 EntityState를 받을 클라이언트. Update마다 비우고 다시 쓴다.
    to_clients: ToClients,       // gw 하나에 보낼 ToClients의 머리. payload는 비워 둔다.
    updates_received: Counter,
    update_tick_gaps: Counter,
    node_spawns: Counter, // step이 요청한 spawn. 부하 테스트가 게임이 entity를 만드는지 본다.
    node_despawns: Counter, // step이 요청해 table에서 지운 despawn
    unknown_id: Dropped,
    not_authority: Dropped,
    late_or_duplicate: Dropped,
    too_far_ahead: Dropped,
    not_single_field: Dropped,
}

impl Entities {
    pub fn new(spawns: Vec<Spawn>, interest: f32) -> Self {
        let held: Vec<_> = spawns
            .into_iter()
            .map(|s| SpawnRequest {
                client: None,
                x: s.x,
                y: s.y,
                content: s.content,
                nickname: s.nickname,
            })
            .collect();
        Self {
            entities: HashMap::new(),
            nicknames: held
                .iter()
                .filter(|r| !r.nickname.is_empty())
                .map(|r| (r.nickname.clone(), r.client))
                .collect(),
            next_id: 0,
            held,
            out: Vec::new(),
            heads: BytesMut::with_capacity(HEAD_BUF),
            receivers: Vec::new(),
            interest,
            players: HashMap::new(),
            index: Grid::new([], |&(x, y, _)| (x, y)),
            indexed: None,
            clients: Vec::new(),
            to_clients: ToClients::default(),
            updates_received: counter!("updates_received_total"),
            update_tick_gaps: counter!("update_tick_gaps_total"),
            node_spawns: counter!("node_spawns_total"),
            node_despawns: counter!("node_despawns_total"),
            // 이유마다 미리 등록해 0부터 낸다. 처음 나타난 시계열의 첫 증가는 rate에 잡히지 않는다.
            unknown_id: Dropped::new("unknown_id"),
            not_authority: Dropped::new("not_authority"),
            late_or_duplicate: Dropped::new("late_or_duplicate"),
            too_far_ahead: Dropped::new("too_far_ahead"),
            not_single_field: Dropped::new("not_single_field"),
        }
    }

    /// 클라이언트 client(gw, gw가 매긴 클라이언트 번호)의 spawn 요청을 구역 zone의 소유 node owner(peer, node id)에 넘긴다.
    /// 소유 node가 없으면 쥐고 있는다. hub는 게임 상태를 만들 수 없어 id도 넘길 때 매긴다(docs/specs/world/entity-lifecycle.md).
    /// 그 클라이언트의 첫 요청이면 layout이 낸 구역 배치 Packet을 그 클라이언트에 먼저 보낸다. 늦게 붙은 클라이언트는 다음 변경까지 구역 배치를 받지 못하기 때문이다.
    pub fn spawn(
        &mut self,
        (peer, client): (PeerId, u32),
        Spawn {
            x,
            y,
            content,
            nickname,
            ..
        }: Spawn,
        zone: u32,
        owner: Option<(PeerId, u32)>,
        layout: impl FnOnce() -> Bytes,
    ) -> Drain<'_, Out> {
        use x2::proto::{SpawnRejected, spawn_rejected::Reason};
        let requester = Some((peer, client));
        let name = nickname.trim();
        let reason = if name.is_empty() {
            Some(Reason::Empty)
        } else if name.chars().count() > 12 {
            Some(Reason::TooLong)
        } else if self.nicknames.contains_key(name) {
            Some(Reason::Duplicate)
        } else {
            None
        };
        if let Some(reason) = reason {
            let packet = Packet {
                body: Some(Body::SpawnRejected(SpawnRejected {
                    reason: reason as i32,
                })),
            };
            self.send_to_client((peer, client), packet.encode_to_vec().into());
            return self.out.drain(..);
        }
        let nickname = if name.len() == nickname.len() {
            nickname
        } else {
            name.to_owned()
        };
        self.nicknames.insert(nickname.clone(), requester);
        let requested = self.entities.values().any(|e| e.client == requester)
            || self.held.iter().any(|r| r.client == requester);
        if !requested {
            self.send_to_client((peer, client), layout());
        }
        let request = SpawnRequest {
            client: requester,
            nickname,
            x,
            y,
            content,
        };
        self.place_or_hold(request, zone, owner)
    }

    pub fn node_spawn(
        &mut self,
        s: Spawn,
        zone: u32,
        owner: Option<(PeerId, u32)>,
    ) -> Drain<'_, Out> {
        self.node_spawns.increment(1);
        self.place_or_hold(
            SpawnRequest {
                client: None,
                x: s.x,
                y: s.y,
                content: s.content,
                nickname: String::new(),
            },
            zone,
            owner,
        )
    }

    fn place_or_hold(
        &mut self,
        request: SpawnRequest,
        zone: u32,
        owner: Option<(PeerId, u32)>,
    ) -> Drain<'_, Out> {
        match owner {
            Some(owner) => self.place(request, zone, owner),
            None => {
                info!(client = ?request.client, x = request.x, y = request.y, zone, "spawn held: no node owns the zone");
                self.held.push(request);
            }
        }
        self.out.drain(..)
    }

    /// 구역 zone의 소유 node가 owner(peer, node id)로 정해졌다. 그 구역으로 온 spawn 요청을 쥐고 있었으면 온 순서대로 넘긴다.
    pub fn owner_changed(
        &mut self,
        zones: &Zones,
        zone: u32,
        owner: (PeerId, u32),
    ) -> Drain<'_, Out> {
        let mut held = std::mem::take(&mut self.held);
        for request in held.extract_if(.., |r| zones.zone_of(r.x, r.y) == zone) {
            self.place(request, zone, owner);
        }
        self.held = held;
        self.out.drain(..)
    }

    /// gw의 클라이언트 client가 떠났다. 그 클라이언트가 spawn한 entity를 despawn하고, 쥔 그 클라이언트의 spawn 요청은 버린다.
    pub fn client_left(&mut self, gw: PeerId, client: u32) -> Drain<'_, Out> {
        self.despawn(|c| c == (gw, client));
        self.held.retain(|r| r.client != Some((gw, client)));
        self.out.drain(..)
    }

    /// gw가 끊겼다. 그 gw의 클라이언트가 spawn한 entity를 despawn하고, 쥔 그 클라이언트들의 spawn 요청은 버린다.
    pub fn gw_disconnected(&mut self, gw: PeerId) -> Drain<'_, Out> {
        self.despawn(|c| c.0 == gw);
        self.held.retain(|r| r.client.is_none_or(|c| c.0 != gw));
        self.out.drain(..)
    }

    /// node peer가 보낸 Update u를 받는다. payload는 u를 담아 받은 Packet 바이트다. 버리면 그 이유(`updates_dropped_total`의 `reason` 라벨 값)를 돌려준다.
    /// 받아들이면 받을 node에 넘기고, EntityState는 관심 범위가 새 위치를 담는 플레이어의 클라이언트와 그 entity를 spawn한 클라이언트, 모든 운영자에 넘긴다(docs/specs/world/interest.md).
    pub fn update(
        &mut self,
        zones: &Zones,
        peer: PeerId,
        payload: Bytes,
        u: Update,
        now_tick: u64,
    ) -> Result<Drain<'_, Out>, &'static str> {
        self.updates_received.increment(1);
        // 받을 클라이언트는 hub tick마다 플레이어 위치로 다시 만든 격자 칸 색인에서 찾는다. 그 tick 안에 움직인 플레이어는 다음 tick부터 반영된다.
        if self.indexed != Some(now_tick) {
            let entities = &self.entities;
            let players = self.players.iter().filter_map(|(&client, id)| {
                entities.get(id).map(|e| (e.update.x, e.update.y, client))
            });
            self.index = Grid::new(players, |&(x, y, _)| (x, y));
            self.indexed = Some(now_tick);
        }
        // table에 없는 id(despawn된 entity의 늦은 Update 포함), 권한 node가 아닌 node가 보낸 것, 늦게 온 것, 중복, 너무 앞선 것은 버린다.
        // 권한 node는 hub가 아는 최신 위치를 담은 구역을 그 tick에 맡은 node다. 구역 배치도 그 tick의 것이다.
        // 여러 이유에 걸려도 아래 순서로 처음 걸린 하나로만 세어, 받은 수가 받아들인 수와 버린 수의 합이 된다.
        let Some(e) = self.entities.get_mut(&u.id) else {
            debug!(
                ?peer,
                id = u.id,
                tick = u.tick,
                "update dropped: unknown id"
            );
            self.unknown_id.counter.increment(1);
            return Err(self.unknown_id.reason);
        };
        let from = zones.zone_at(e.update.x, e.update.y, u.tick);
        let dropped = if zones.authority(from, u.tick) != Some(peer) {
            Some(&self.not_authority)
        } else if u.tick <= e.update.tick {
            Some(&self.late_or_duplicate)
        } else if u.tick > now_tick + MAX_LEAD_TICKS {
            Some(&self.too_far_ahead)
        } else {
            None
        };
        if let Some(Dropped { reason, counter }) = dropped {
            debug!(
                ?peer,
                zone = from,
                id = u.id,
                tick = u.tick,
                now_tick,
                reason,
                "update dropped"
            );
            counter.increment(1);
            return Err(reason);
        }
        // Update는 EntityState의 payload로 다시 인코딩하지 않고 넘긴다. node가 보낸 Packet에는 Update 필드 하나만 있다.
        let Some(update) = body_of(payload.clone()) else {
            warn!(
                ?peer,
                id = u.id,
                "update dropped: not a single-field packet"
            );
            self.not_single_field.counter.increment(1);
            return Err(self.not_single_field.reason);
        };
        let to = zones.zone_at(u.x, u.y, u.tick);
        debug!(
            ?peer,
            zone = to,
            id = u.id,
            tick = u.tick,
            now_tick,
            x = u.x,
            y = u.y,
            "update"
        );
        // 받은 바이트를 다시 인코딩하지 않고, 구역+halo가 새 위치를 담는 node에 넘긴다(docs/specs/world/interest.md). 권한 node는 빼고 넘긴다.
        // 구역을 넘는 Update를 잃으면 어느 node도 이 entity를 움직이지 않으므로 Ordered로 넘긴다.
        // 직전 위치만 담던 node에는 벗어나는 이 Update를 Ordered로 넘긴다. 잃으면 그 node에 ghost가 마지막 위치에 남는다.
        let staying = if to == from {
            Channel::Unreliable
        } else {
            Channel::Ordered
        };
        let receivers = &mut self.receivers;
        receivers.clear();
        receivers.extend(zones.receivers(u.x, u.y, u.tick));
        let exited = zones
            .receivers(e.update.x, e.update.y, u.tick)
            .filter(|p| !receivers.contains(p));
        let nodes = receivers
            .iter()
            .map(|&p| (p, staying))
            .chain(exited.map(|p| (p, Channel::Ordered)));
        for (other, channel) in nodes {
            if other != peer {
                self.out.push(Out {
                    to: To::Node(other),
                    channel,
                    head: Bytes::new(),
                    body: payload.clone(),
                });
            }
        }
        let (x, y, r) = (u.x, u.y, self.interest);
        let clients = &mut self.clients;
        clients.clear();
        clients.extend(e.client);
        clients.extend(
            self.index
                .around(x, y, r)
                .filter(|(px, py, _)| (px - x).abs() <= r && (py - y).abs() <= r)
                .map(|&(_, _, client)| client),
        );
        EntityState {
            update: None,
            zone: to,
        }
        .encode_head(update.len(), &mut self.heads);
        let state = self.heads.split().freeze();
        // gw마다 그 gw의 클라이언트를 모아 ToClients 하나로 넘긴다. payload는 EntityState 머리 뒤에 받은 Update 바이트를 이은 것이다.
        while let Some(&(gw, _)) = clients.first() {
            let ids = &mut self.to_clients.clients;
            ids.clear();
            ids.extend(clients.extract_if(.., |c| c.0 == gw).map(|c| c.1));
            ids.sort_unstable();
            ids.dedup();
            self.to_clients
                .encode_head(state.len() + update.len(), &mut self.heads);
            self.heads.extend_from_slice(&state);
            self.out.push(Out {
                to: To::Gw(gw),
                channel: Channel::Unreliable,
                head: self.heads.split().freeze(),
                body: update.clone(),
            });
        }
        self.out.push(Out {
            to: To::Operators,
            channel: Channel::Unreliable,
            head: state,
            body: update,
        });
        if to != from {
            info!(id = u.id, from, to, tick = u.tick, "zone crossed");
        }
        // spawn 때의 tick 0은 받아들인 Update가 아니다.
        if e.update.tick != 0 && u.tick - e.update.tick - 1 > 2 {
            self.update_tick_gaps.increment(1);
        }
        e.update = u;
        Ok(self.out.drain(..))
    }

    /// node의 step이 보낸 entity 메시지와, 권한 node가 아니라서 node가 되돌린 것. payload는 entity id에게 가는 그 메시지를 담아 받은 Packet 바이트다.
    /// hub가 아는 최신 위치를 hub tick now_tick의 다음 tick에 맡은 권한 node에 받은 바이트 그대로 넘긴다. despawn된 entity에게 가는 것은 버린다(docs/specs/world/simulation.md).
    /// 받는 node는 다음 tick 시작에 적용하고, 조금 앞선 node가 이양 tick에 되돌린 것은 hub tick 이양 tick−1에 닿는다(docs/specs/world/clock.md).
    pub fn node_message(
        &self,
        zones: &Zones,
        id: u32,
        now_tick: u64,
        payload: Bytes,
    ) -> Option<Out> {
        let node = self.message_node(zones, id, now_tick)?;
        Some(Out {
            to: To::Node(node),
            channel: Channel::Unordered,
            head: Bytes::new(),
            body: payload,
        })
    }

    /// 구역 range와 그 halo가 담는 entity의 최신 상태. join한 node의 Welcome에 담는다.
    pub fn reaching(&self, range: &Zone, halo: f32) -> Vec<Update> {
        self.entities
            .values()
            .filter(|e| range.reaches(e.update.x, e.update.y, halo))
            .map(|e| e.update.clone())
            .collect()
    }

    /// entity마다 hub가 아는 최신 위치. 분할 선을 정할 때 쓴다.
    pub fn positions(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.entities.values().map(|e| (e.update.x, e.update.y))
    }

    /// node가 hub tick now_tick에 받은 entity id에게 가는 메시지를 넘길 node. 그 다음 tick에 hub가 아는 최신 위치를 맡은 권한 node다.
    fn message_node(&self, zones: &Zones, id: u32, now_tick: u64) -> Option<PeerId> {
        Self::authority(zones, self.entities.get(&id)?, now_tick + 1)
    }

    /// 권한 node의 step이 보낸 자기 despawn 요청 d. payload는 d를 담아 받은 Packet 바이트다.
    /// id가 table에 있을 때만 지우고 id만 실은 Despawn을 모든 node와 gw에 보내며, 실려 온 entity 메시지를 node_message처럼 넘긴다.
    /// 없으면 요청과 메시지를 모두 버린다. 이양 중 두 node가 같은 entity를 각자 지워도 먼저 닿은 요청 하나만 효과를 낸다(docs/specs/world/entity-lifecycle.md).
    pub fn node_despawn(
        &mut self,
        zones: &Zones,
        d: Despawn,
        payload: Bytes,
        now_tick: u64,
    ) -> Drain<'_, Out> {
        if let Some(e) = self.entities.remove(&d.id) {
            if !e.nickname.is_empty() {
                self.nicknames.remove(&e.nickname);
            }
            info!(id = d.id, "despawn");
            self.node_despawns.increment(1);
            // 실린 메시지가 없으면 받은 바이트가 곧 id만 실은 Despawn이다.
            let broadcast = if d.messages.is_empty() {
                payload
            } else {
                despawn_packet(d.id)
            };
            self.out.push(Out::despawn(broadcast));
            for m in d.messages {
                let Some(node) = self.message_node(zones, m.id, now_tick) else {
                    continue;
                };
                let packet = Packet {
                    body: Some(Body::EntityMessage(EntityMessage {
                        from_client: false,
                        ..m
                    })),
                };
                self.out.push(Out {
                    to: To::Node(node),
                    channel: Channel::Unordered,
                    head: Bytes::new(),
                    body: packet.encode_to_vec().into(),
                });
            }
        }
        self.out.drain(..)
    }

    /// gone이 고른 클라이언트가 spawn한 entity를 table에서 지우고, Despawn을 모든 node와 gw에 보낼 것에 더한다.
    /// 그 클라이언트들의 플레이어를 잊고, 떠난 클라이언트가 EntityState를 받지 않게 격자 칸 색인을 다음 Update에 다시 만든다.
    fn despawn(&mut self, gone: impl Fn((PeerId, u32)) -> bool) {
        self.nicknames
            .retain(|_, client| !client.is_some_and(&gone));
        self.players.retain(|&client, _| !gone(client));
        self.indexed = None;
        let out = &mut self.out;
        self.entities.retain(|&id, e| {
            if !e.client.is_some_and(&gone) {
                return true;
            }
            info!(id, "despawn");
            out.push(Out::despawn(despawn_packet(id)));
            false
        });
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    /// 요청에 id를 매겨 entity table에 적고, 요청한 클라이언트가 있으면 Spawned를, 구역 zone의 소유 node(peer, node id)에 Spawn을 보낼 것에 더한다.
    /// 요청한 클라이언트의 첫 entity면 그 클라이언트의 플레이어로 적는다.
    /// Spawn에는 요청한 클라이언트가 있는지를 from_client로 적는다. 클라이언트가 적은 값은 쓰지 않는다(docs/specs/world/entity-lifecycle.md).
    fn place(
        &mut self,
        SpawnRequest {
            client,
            x,
            y,
            content,
            nickname,
        }: SpawnRequest,
        zone: u32,
        (owner, node): (PeerId, u32),
    ) {
        let id = self.next_id;
        self.next_id += 1;
        info!(?client, id, x, y, zone, node, "spawn");
        self.entities.insert(
            id,
            Entity {
                update: Update {
                    id,
                    tick: 0,
                    x,
                    y,
                    state: Bytes::new(),
                },
                client,
                nickname: nickname.clone(),
            },
        );
        if let Some(client) = client {
            self.players.entry(client).or_insert(id);
            let spawned = Packet {
                body: Some(Body::Spawned(Spawned { id })),
            };
            self.send_to_client(client, spawned.encode_to_vec().into());
        }
        self.out.push(Out {
            to: To::Node(owner),
            channel: Channel::Ordered,
            head: Bytes::new(),
            body: Bytes::from(
                Packet {
                    body: Some(Body::Spawn(Spawn {
                        id,
                        x,
                        y,
                        content,
                        from_client: client.is_some(),
                        nickname,
                    })),
                }
                .encode_to_vec(),
            ),
        });
    }

    /// Packet 바이트 packet을 ToClient로 감싸 gw의 클라이언트 client(gw, gw가 매긴 클라이언트 번호)에 Ordered로 보낼 것에 더한다.
    fn send_to_client(&mut self, (gw, client): (PeerId, u32), packet: Bytes) {
        let mut head = BytesMut::new();
        ToClient {
            client,
            payload: Bytes::new(),
        }
        .encode_head(packet.len(), &mut head);
        self.out.push(Out {
            to: To::Gw(gw),
            channel: Channel::Ordered,
            head: head.freeze(),
            body: packet,
        });
    }

    /// entity e를 tick에 움직이는 node. hub가 아는 최신 위치를 담은 구역을 그 tick에 맡은 node다.
    fn authority(zones: &Zones, e: &Entity, tick: u64) -> Option<PeerId> {
        zones.authority(zones.zone_at(e.update.x, e.update.y, tick), tick)
    }

    /// 클라이언트 client가 entity id에게 보낸 것(입력, entity 메시지)을 tick에 넘길 node.
    /// 그 클라이언트가 spawn한 entity가 아니거나(없는 entity, 남의 entity) 권한 node가 없는 구역이면 None이다.
    fn client_route(
        &self,
        zones: &Zones,
        client: (PeerId, u32),
        id: u32,
        tick: u64,
    ) -> Option<PeerId> {
        self.entities
            .get(&id)
            .filter(|e| e.client == Some(client))
            .and_then(|e| Self::authority(zones, e, tick))
    }

    /// 클라이언트 client가 entity id에게 보낸 입력 payload를, hub가 아는 위치를 담은 구역을 입력의 tick에 맡은 node에 받은 바이트 그대로 넘긴다(docs/specs/world/input.md).
    /// 이양은 미래 tick으로 미리 정해져 있어, 이양 tick 뒤의 입력은 새 소유 node로 간다.
    /// 없는 entity나 남의 entity를 가리킨 입력, 권한 node가 없는 구역의 입력은 버린다.
    pub fn input(
        &self,
        zones: &Zones,
        client: (PeerId, u32),
        id: u32,
        tick: u64,
        payload: Bytes,
    ) -> Option<Out> {
        let node = self.client_route(zones, client, id, tick)?;
        Some(Out {
            to: To::Node(node),
            channel: Channel::Unreliable,
            head: Bytes::new(),
            body: payload,
        })
    }

    /// 클라이언트 client가 보낸 entity 메시지 m도 입력처럼 그 entity를 spawn한 클라이언트의 것만, tick의 권한 node에 넘긴다.
    /// 클라이언트가 from_client에 무엇을 적었든 켜서, 게임이 클라이언트가 보낼 수 있는 내용만 받게 한다(docs/specs/world/simulation.md).
    pub fn client_message(
        &self,
        zones: &Zones,
        client: (PeerId, u32),
        m: EntityMessage,
        tick: u64,
    ) -> Option<Out> {
        let node = self.client_route(zones, client, m.id, tick)?;
        let m = EntityMessage {
            from_client: true,
            ..m
        };
        Some(Out {
            to: To::Node(node),
            channel: Channel::Unordered,
            head: Bytes::new(),
            body: Packet {
                body: Some(Body::EntityMessage(m)),
            }
            .encode_to_vec()
            .into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zones::tests::{handoff, owned_grid, peer};
    use x2::SIM_TICK;
    use x2::proto::{ToClients, ZoneInfo, ZoneLayout};

    const INTEREST: f32 = 20.0;

    #[test]
    fn held_nickname_is_reserved_until_its_client_leaves() {
        let mut entities = Entities::new(vec![], INTEREST);
        let at = Spawn {
            nickname: "held".into(),
            ..Default::default()
        };
        let gw = peer(100);
        drop(entities.spawn((gw, 1), at.clone(), 0, None, layout));
        let owner = Some((peer(1), 0));
        let rejected: Vec<_> = entities
            .spawn((gw, 2), at.clone(), 0, owner, layout)
            .map(sent)
            .collect();
        assert_duplicate(&rejected, gw, 2);
        drop(entities.client_left(gw, 1));
        assert!(
            entities
                .spawn((gw, 2), at, 0, owner, layout)
                .map(sent)
                .any(|out| out == (To::Gw(gw), spawned(2, 0)))
        );
    }

    fn assert_duplicate(out: &[(To, Body)], gw: PeerId, client: u32) {
        assert!(
            matches!(out, [(To::Gw(to), Body::ToClient(c))] if *to == gw && c.client == client && matches!(Packet::decode(c.payload.clone()).unwrap().body, Some(Body::SpawnRejected(r)) if r.reason() == x2::proto::spawn_rejected::Reason::Duplicate))
        );
    }

    #[test]
    fn spawn_list_reserves_resident_nicknames_before_nodes_join() {
        let gw = peer(100);
        let at = Spawn {
            nickname: "주민1".into(),
            ..Default::default()
        };
        let mut entities = Entities::new(vec![at.clone()], INTEREST);
        let out: Vec<_> = entities
            .spawn((gw, 1), at, 0, None, layout)
            .map(sent)
            .collect();
        assert_duplicate(&out, gw, 1);
    }
    #[test]
    fn invalid_nicknames_are_rejected_without_consuming_ids() {
        use x2::proto::spawn_rejected::Reason::{Duplicate, Empty, TooLong};
        let mut entities = Entities::new(vec![], INTEREST);
        let mut request = |name: &str| {
            entities
                .spawn(
                    (peer(100), 1),
                    Spawn {
                        nickname: name.into(),
                        ..Default::default()
                    },
                    0,
                    Some((peer(1), 0)),
                    layout,
                )
                .map(sent)
                .filter_map(|(_, body)| match body {
                    Body::ToClient(c) if c.client == 1 => Packet::decode(c.payload).unwrap().body,
                    _ => None,
                })
                .filter(|b| !matches!(b, Body::ZoneLayout(_)))
                .collect::<Vec<_>>()
        };
        let rejected = |reason| {
            vec![Body::SpawnRejected(x2::proto::SpawnRejected {
                reason: reason as i32,
            })]
        };
        for (name, reason) in [
            ("", Empty),
            ("  ", Empty),
            ("가나다라마바사아자차카타파", TooLong),
        ] {
            assert_eq!(request(name), rejected(reason));
        }
        assert_eq!(
            request(" 가나다라마바사아자차카타 "),
            [Body::Spawned(Spawned { id: 0 })]
        );
        assert_eq!(request("가나다라마바사아자차카타"), rejected(Duplicate));
        assert_eq!(request("new"), [Body::Spawned(Spawned { id: 1 })]);
    }

    /// run처럼 (x, y)를 담은 구역의 소유 node에 client의 spawn을 넘긴다. node id는 0으로 둔다.
    fn spawn(
        entities: &mut Entities,
        zones: &Zones,
        client: (PeerId, u32),
        x: f32,
        y: f32,
    ) -> Vec<Out> {
        let zone = zones.zone_of(x, y);
        let at = Spawn {
            nickname: format!("n{}", entities.len()),
            x,
            y,
            ..Default::default()
        };
        let owner = zones.owner(zone).map(|p| (p, 0));
        entities.spawn(client, at, zone, owner, layout).collect()
    }

    /// run이 보내는 구역 배치 대신 쓰는 ZoneLayout Packet
    fn layout() -> Bytes {
        let zone = ZoneInfo {
            zone: 0,
            x_max: 500.0,
            y_max: 500.0,
            node: Some(0),
            ..Default::default()
        };
        Packet {
            body: Some(Body::ZoneLayout(ZoneLayout {
                zones: vec![zone],
                ..Default::default()
            })),
        }
        .encode_to_vec()
        .into()
    }

    /// 클라이언트의 첫 spawn 요청에만 그 클라이언트에 구역 배치를 보낸다. 같은 클라이언트의 다음 요청에는 보내지 않는다.
    #[test]
    fn a_client_gets_the_zone_layout_with_its_first_spawn_only() {
        let (zones, _) = owned_grid();
        let mut entities = Entities::new(Vec::new(), INTEREST);
        let mut spawn = |x| -> Vec<_> {
            spawn(&mut entities, &zones, (peer(100), 1), x, 100.0)
                .into_iter()
                .map(sent)
                .collect()
        };

        let first = spawn(100.0);
        let second = spawn(600.0);

        let at = |id, x| {
            Body::Spawn(Spawn {
                id,
                x,
                y: 100.0,
                nickname: format!("n{id}"),
                content: Bytes::new(),
                from_client: true,
            })
        };
        let layout = Body::ToClient(ToClient {
            client: 1,
            payload: layout(),
        });
        assert_eq!(
            first,
            [
                (To::Gw(peer(100)), layout),
                (To::Gw(peer(100)), spawned(1, 0)),
                (To::Node(peer(1)), at(0, 100.0)),
            ]
        );
        assert_eq!(
            second,
            [
                (To::Gw(peer(100)), spawned(1, 1)),
                (To::Node(peer(2)), at(1, 600.0)),
            ]
        );
    }

    /// 클라이언트가 보낸 입력은 그 클라이언트가 spawn한 entity의 권한 node로만 간다. 남의 entity나 없는 entity에게 가는 것은 버린다.
    #[test]
    fn a_client_input_reaches_only_the_entity_it_spawned() {
        let (zones, now) = owned_grid();
        let tick = now / SIM_TICK.as_micros() as u64;
        let (mine, other) = ((peer(100), 1), (peer(100), 2));
        let mut entities = Entities::new(Vec::new(), INTEREST);
        spawn(&mut entities, &zones, mine, 100.0, 100.0); // id 0
        spawn(&mut entities, &zones, mine, 600.0, 100.0); // id 1
        spawn(&mut entities, &zones, other, 100.0, 100.0); // id 2
        let input = Bytes::from_static(b"input");
        let to = |id| {
            entities
                .input(&zones, mine, id, tick, input.clone())
                .map(|out| out.to)
        };

        assert_eq!(to(0), Some(To::Node(peer(1))));
        assert_eq!(to(1), Some(To::Node(peer(2))));
        assert_eq!(to(2), None);
        assert_eq!(to(3), None);
    }

    /// 클라이언트가 보낸 entity 메시지는 클라이언트가 무엇을 적었든 클라이언트의 것으로 표시해 권한 node에 넘긴다. id와 내용은 그대로다.
    #[test]
    fn a_client_entity_message_is_marked_as_from_a_client() {
        let (zones, now) = owned_grid();
        let tick = now / SIM_TICK.as_micros() as u64;
        let mine = (peer(100), 1);
        let mut entities = Entities::new(Vec::new(), INTEREST);
        spawn(&mut entities, &zones, mine, 100.0, 100.0); // id 0
        for from_client in [false, true] {
            let sent = EntityMessage {
                id: 0,
                content: Bytes::from_static(b"hit"),
                from_client,
            };
            let out = entities.client_message(&zones, mine, sent, tick).unwrap();
            assert_eq!(out.to, To::Node(peer(1)));
            let Packet {
                body: Some(Body::EntityMessage(forwarded)),
            } = Packet::decode(out.body).unwrap()
            else {
                panic!("not an entity message")
            };
            assert_eq!(
                forwarded,
                EntityMessage {
                    id: 0,
                    content: Bytes::from_static(b"hit"),
                    from_client: true,
                }
            );
        }
    }

    /// node가 보낸 entity 메시지는 hub tick의 다음 tick에 권한 node인 곳으로 간다. 이양 tick 하나 앞이면 새 권한 node, 둘 앞이면 옛 권한 node다.
    #[test]
    fn a_node_entity_message_goes_to_the_authority_of_the_next_tick() {
        let (mut zones, now) = owned_grid();
        let mut entities = Entities::new(Vec::new(), INTEREST);
        spawn(&mut entities, &zones, (peer(100), 1), 100.0, 100.0); // id 0, 구역 0
        let new = peer(5);
        let h = handoff(&mut zones, new, now);
        let to = |now_tick| {
            entities
                .node_message(&zones, 0, now_tick, Bytes::new())
                .map(|out| out.to)
        };

        assert_eq!(to(h.from_tick - 1), Some(To::Node(new)));
        assert_eq!(to(h.from_tick - 2), Some(To::Node(peer(1))));
    }

    /// 보낼 것 하나의 곳과 head와 body를 이은 Packet의 body
    fn sent(out: Out) -> (To, Body) {
        let packet = Packet::decode([out.head, out.body].concat().as_slice()).unwrap();
        (out.to, packet.body.unwrap())
    }

    fn spawned(client: u32, id: u32) -> Body {
        Body::ToClient(ToClient {
            client,
            payload: Packet {
                body: Some(Body::Spawned(Spawned { id })),
            }
            .encode_to_vec()
            .into(),
        })
    }

    #[test]
    fn a_node_spawn_gets_a_hub_id_and_lasts_until_self_despawn() {
        let (zones, _) = owned_grid();
        let mut entities = Entities::new(vec![], INTEREST);
        let gw = peer(100);
        spawn(&mut entities, &zones, (gw, 1), 100.0, 100.0);
        let child = Spawn {
            x: 600.0,
            y: 100.0,
            content: Bytes::from_static(b"child"),
            ..Default::default()
        };
        assert_eq!(entities.node_spawn(child.clone(), 1, None).count(), 0);
        drop(entities.gw_disconnected(gw));
        let placed: Vec<_> = entities
            .owner_changed(&zones, 1, (peer(2), 1))
            .map(sent)
            .collect();
        assert_eq!(
            placed,
            [(To::Node(peer(2)), Body::Spawn(Spawn { id: 1, ..child }))]
        );
        assert_eq!(entities.positions().collect::<Vec<_>>(), [(600.0, 100.0)]);
        assert_eq!(
            node_despawn(&mut entities, &zones, id_only(1), 0),
            [(To::All, despawned(1))]
        );
        assert_eq!(entities.len(), 0);
    }

    /// run처럼 요청 d를 Packet 바이트와 함께 hub tick tick에 넘긴다.
    fn node_despawn(
        entities: &mut Entities,
        zones: &Zones,
        d: Despawn,
        tick: u64,
    ) -> Vec<(To, Body)> {
        let payload = Packet {
            body: Some(Body::Despawn(d.clone())),
        }
        .encode_to_vec()
        .into();
        entities
            .node_despawn(zones, d, payload, tick)
            .map(sent)
            .collect()
    }

    fn id_only(id: u32) -> Despawn {
        Despawn {
            id,
            messages: vec![],
        }
    }

    fn despawned(id: u32) -> Body {
        Body::Despawn(id_only(id))
    }

    /// 이양 중 두 node가 같은 entity를 각자 지우며 효과를 실어 보내도, 먼저 닿은 요청 하나만 효과를 받는 entity의 권한 node로 넘긴다.
    /// 방송하는 Despawn에는 id만 싣는다. 이미 지운 id의 요청은 아무것도 내지 않는다.
    #[test]
    fn only_the_first_self_despawn_of_an_entity_delivers_its_effects() {
        let (zones, now) = owned_grid();
        let tick = now / SIM_TICK.as_micros() as u64;
        let effect = |content: &'static [u8]| EntityMessage {
            id: 0,
            content: Bytes::from_static(content),
            from_client: false,
        };
        let request = |content| Despawn {
            id: 1,
            messages: vec![effect(content)],
        };
        for (first, second) in [(&b"heal"[..], &b"late"[..]), (b"late", b"heal")] {
            let mut entities = Entities::new(vec![], INTEREST);
            spawn(&mut entities, &zones, (peer(100), 1), 100.0, 100.0); // id 0, 구역 0
            spawn(&mut entities, &zones, (peer(100), 2), 600.0, 100.0); // id 1, 구역 1
            assert_eq!(
                node_despawn(&mut entities, &zones, request(first), tick),
                [
                    (To::All, despawned(1)),
                    (To::Node(peer(1)), Body::EntityMessage(effect(first))),
                ]
            );
            assert_eq!(
                node_despawn(&mut entities, &zones, request(second), tick),
                []
            );
            assert_eq!(entities.len(), 1);
        }
    }

    #[test]
    fn a_self_despawn_drops_effects_for_entities_already_gone() {
        let (zones, now) = owned_grid();
        let tick = now / SIM_TICK.as_micros() as u64;
        let mut entities = Entities::new(vec![], INTEREST);
        spawn(&mut entities, &zones, (peer(100), 1), 100.0, 100.0); // id 0
        let gone = EntityMessage {
            id: 7,
            ..Default::default()
        };
        let request = Despawn {
            id: 0,
            messages: vec![gone],
        };
        assert_eq!(
            node_despawn(&mut entities, &zones, request, tick),
            [(To::All, despawned(0))]
        );
    }

    /// 소유 node가 없는 구역으로 온 spawn 요청은 쥐고 있다가, 그 구역의 소유 node가 정해지면 그때 id를 매겨 넘긴다. 다른 구역의 요청은 계속 쥔다.
    #[test]
    fn a_held_spawn_goes_to_the_new_owner_of_its_zone() {
        let (zones, _) = owned_grid();
        let npc = Spawn {
            x: 100.0,
            y: 100.0,
            content: Bytes::from_static(b"npc"),
            nickname: "주민1".into(),
            ..Default::default()
        };
        let mut entities = Entities::new(vec![npc], INTEREST);
        let at = Spawn {
            nickname: "held".into(),
            x: 600.0,
            y: 100.0,
            ..Default::default()
        };
        // 클라이언트의 첫 요청이라 구역 배치만 간다.
        let held: Vec<_> = entities
            .spawn((peer(100), 1), at, 1, None, layout)
            .map(|out| out.to)
            .collect();
        assert_eq!(held, [To::Gw(peer(100))]);

        let zone0: Vec<_> = entities
            .owner_changed(&zones, 0, (peer(1), 0))
            .map(sent)
            .collect();
        let zone1: Vec<_> = entities
            .owner_changed(&zones, 1, (peer(2), 1))
            .map(sent)
            .collect();

        let npc = Spawn {
            id: 0,
            x: 100.0,
            y: 100.0,
            content: Bytes::from_static(b"npc"),
            from_client: false,
            nickname: "주민1".into(),
        };
        assert_eq!(zone0, [(To::Node(peer(1)), Body::Spawn(npc))]);
        let player = Spawn {
            id: 1,
            x: 600.0,
            y: 100.0,
            content: Bytes::new(),
            from_client: true,
            nickname: "held".into(),
        };
        assert_eq!(
            zone1,
            [
                (To::Gw(peer(100)), spawned(1, 1)),
                (To::Node(peer(2)), Body::Spawn(player)),
            ]
        );
    }

    /// 떠난 클라이언트가 spawn한 entity만 despawn되고, 그 클라이언트의 쥔 spawn 요청은 소유 node가 정해져도 넘기지 않는다.
    #[test]
    fn a_leaving_client_despawns_its_entities_and_cancels_its_held_spawns() {
        let (zones, now) = owned_grid();
        let tick = now / SIM_TICK.as_micros() as u64;
        let (mine, other) = ((peer(100), 1), (peer(100), 2));
        let mut entities = Entities::new(Vec::new(), INTEREST);
        spawn(&mut entities, &zones, mine, 100.0, 100.0); // id 0
        spawn(&mut entities, &zones, other, 100.0, 100.0); // id 1
        let at = Spawn {
            nickname: "held".into(),
            x: 600.0,
            y: 100.0,
            ..Default::default()
        };
        assert_eq!(entities.spawn(mine, at, 1, None, layout).count(), 0);

        let left: Vec<_> = entities.client_left(mine.0, mine.1).map(sent).collect();

        assert_eq!(
            left,
            [(
                To::All,
                Body::Despawn(Despawn {
                    id: 0,
                    messages: vec![]
                })
            )]
        );
        assert_eq!(entities.len(), 1);
        assert!(
            entities
                .input(&zones, other, 1, tick, Bytes::new())
                .is_some()
        );
        assert_eq!(entities.owner_changed(&zones, 1, (peer(2), 1)).count(), 0);
    }

    /// 끊긴 gw의 클라이언트가 spawn한 entity만 despawn되고, 그 클라이언트들의 쥔 spawn 요청만 버린다. spawn 목록의 요청은 계속 쥔다.
    #[test]
    fn a_disconnected_gw_despawns_its_clients_entities_and_cancels_their_held_spawns() {
        let (zones, _) = owned_grid();
        let (gone, stays) = (peer(100), peer(101));
        let npc = Spawn {
            nickname: "주민1".into(),
            x: 600.0,
            y: 100.0,
            content: Bytes::new(),
            ..Default::default()
        };
        let mut entities = Entities::new(vec![npc], INTEREST);
        spawn(&mut entities, &zones, (gone, 1), 100.0, 100.0); // id 0
        spawn(&mut entities, &zones, (gone, 2), 100.0, 100.0); // id 1
        spawn(&mut entities, &zones, (stays, 1), 100.0, 100.0); // id 2
        let at = Spawn {
            nickname: "held".into(),
            x: 600.0,
            y: 100.0,
            ..Default::default()
        };
        assert_eq!(entities.spawn((gone, 1), at, 1, None, layout).count(), 0);

        let mut despawned: Vec<_> = entities
            .gw_disconnected(gone)
            .map(|out| match sent(out) {
                (To::All, Body::Despawn(Despawn { id, messages })) if messages.is_empty() => id,
                other => panic!("not a despawn: {other:?}"),
            })
            .collect();
        despawned.sort();

        assert_eq!(despawned, [0, 1]);
        assert_eq!(entities.len(), 1);
        let released: Vec<_> = entities
            .owner_changed(&zones, 1, (peer(2), 1))
            .map(sent)
            .collect();
        assert!(matches!(
            released[..],
            [(
                To::Node(_),
                Body::Spawn(Spawn {
                    from_client: false,
                    ..
                })
            )]
        ));
    }

    fn payload(u: &Update) -> Bytes {
        Packet {
            body: Some(Body::Update(u.clone())),
        }
        .encode_to_vec()
        .into()
    }

    #[test]
    fn tick_gaps_count_only_when_more_than_two_ticks_are_missing() {
        let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
        let handle = recorder.handle();
        metrics::with_local_recorder(&recorder, || {
            let (zones, now) = owned_grid();
            let first = now / SIM_TICK.as_micros() as u64 + 1;
            let mut entities = Entities::new(Vec::new(), INTEREST);
            let assert_count = |count| {
                let expected = format!("update_tick_gaps_total {count}");
                assert!(handle.render().lines().any(|line| line == expected));
            };
            assert_count(0);
            spawn(&mut entities, &zones, (peer(100), 1), 100.0, 100.0);
            for (tick, count) in [(first, 0), (first + 3, 0), (first + 7, 1)] {
                let u = Update {
                    tick,
                    x: 100.0,
                    y: 100.0,
                    ..Default::default()
                };
                drop(
                    entities
                        .update(&zones, peer(1), payload(&u), u, tick)
                        .unwrap(),
                );
                assert_count(count);
            }
        });
    }

    /// 권한 node가 보낸 제때의 Update만 받아 gw에 넘기고 table을 고친다. 버리는 이유가 여럿이면 없는 id, 권한 node 아님, 늦음·중복, 너무 앞섬, 필드 하나가 아님의 순서로 처음 걸린 것이다.
    #[test]
    fn an_update_is_accepted_only_from_the_authority_in_time() {
        let (zones, now) = owned_grid();
        let tick = now / SIM_TICK.as_micros() as u64;
        let mut entities = Entities::new(Vec::new(), INTEREST);
        spawn(&mut entities, &zones, (peer(100), 1), 100.0, 100.0); // id 0
        let (authority, other) = (peer(1), peer(2));
        let u = Update {
            id: 0,
            tick: tick + 1,
            x: 110.0,
            y: 100.0,
            state: Bytes::from_static(b"state"),
        };
        let mut update = |peer, u: Update, payload: Bytes| {
            entities
                .update(&zones, peer, payload, u, tick)
                .map(|outs| outs.map(sent).collect::<Vec<_>>())
        };

        let unknown = Update { id: 9, ..u.clone() };
        assert_eq!(
            update(authority, unknown.clone(), payload(&unknown)),
            Err("unknown_id")
        );
        assert_eq!(update(other, u.clone(), payload(&u)), Err("not_authority"));
        let ahead = Update {
            tick: tick + 3,
            ..u.clone()
        };
        assert_eq!(
            update(authority, ahead.clone(), payload(&ahead)),
            Err("too_far_ahead")
        );
        let two_fields = [payload(&u), payload(&u)].concat().into();
        assert_eq!(
            update(authority, u.clone(), two_fields),
            Err("not_single_field")
        );
        let state = Packet {
            body: Some(Body::EntityState(EntityState {
                update: Some(u.clone()),
                zone: 0,
            })),
        };
        let to_spawner = ToClients {
            clients: vec![1],
            payload: state.encode_to_vec().into(),
        };
        assert_eq!(
            update(authority, u.clone(), payload(&u)),
            Ok(vec![
                (To::Gw(peer(100)), Body::ToClients(to_spawner)),
                (To::Operators, state.body.unwrap()),
            ])
        );
        assert_eq!(
            update(authority, u.clone(), payload(&u)),
            Err("late_or_duplicate")
        );
    }

    /// 권한 node peer(1)이 hub tick tick에 보낸, entity id를 (x, y)로 옮긴 tick + 1의 Update를 받는다.
    /// gw마다 받을 클라이언트를 돌려주고, 실린 것이 그 Update의 EntityState인지, 운영자도 그것을 받는지 본다.
    fn update_to(
        entities: &mut Entities,
        zones: &Zones,
        id: u32,
        (x, y): (f32, f32),
        tick: u64,
    ) -> Vec<(To, Vec<u32>)> {
        let u = Update {
            id,
            tick: tick + 1,
            x,
            y,
            ..Default::default()
        };
        let mut operators = 0;
        let gws = entities
            .update(zones, peer(1), payload(&u), u.clone(), tick)
            .unwrap()
            .filter_map(|out| match sent(out) {
                (To::Operators, Body::EntityState(s)) => {
                    assert_eq!(s.update.as_ref(), Some(&u));
                    operators += 1;
                    None
                }
                (to, Body::ToClients(c)) => {
                    let state = Packet::decode(c.payload).unwrap().body;
                    assert!(
                        matches!(state, Some(Body::EntityState(s)) if s.update.as_ref() == Some(&u))
                    );
                    Some((to, c.clients))
                }
                other => panic!("not an EntityState: {other:?}"),
            })
            .collect();
        assert_eq!(operators, 1);
        gws
    }

    /// EntityState는 관심 범위가 새 위치를 담는 플레이어의 클라이언트와 그 entity를 spawn한 클라이언트에만, gw마다 ToClients 하나로 간다.
    /// 관심 범위는 플레이어를 가운데 둔 절반 폭 20의 정사각형이고, 클라이언트가 처음 spawn한 entity만 그 클라이언트의 플레이어다.
    #[test]
    fn an_entity_state_goes_to_clients_whose_player_is_near_and_to_its_spawner() {
        let (zones, now) = owned_grid();
        let tick = now / SIM_TICK.as_micros() as u64;
        let mut entities = Entities::new(Vec::new(), INTEREST);
        let (a, b) = (peer(100), peer(101));
        spawn(&mut entities, &zones, (a, 1), 100.0, 100.0); // id 0
        spawn(&mut entities, &zones, (a, 2), 120.0, 80.0); // id 1, 관심 범위의 모서리
        spawn(&mut entities, &zones, (b, 1), 90.0, 115.0); // id 2
        spawn(&mut entities, &zones, (b, 2), 300.0, 300.0); // id 3
        spawn(&mut entities, &zones, (b, 2), 100.0, 100.0); // id 4, (b, 2)의 플레이어가 아니다
        spawn(&mut entities, &zones, (a, 3), 121.0, 100.0); // id 5, 관심 범위 밖

        let near = update_to(&mut entities, &zones, 0, (100.0, 100.0), tick);
        assert_eq!(near.len(), 2);
        assert!(near.contains(&(To::Gw(a), vec![1, 2])));
        assert!(near.contains(&(To::Gw(b), vec![1])));
        assert_eq!(
            update_to(&mut entities, &zones, 4, (300.0, 330.0), tick),
            [(To::Gw(b), vec![2])]
        );
    }

    /// 플레이어가 스스로 despawn한 클라이언트는 다시 spawn해도 플레이어가 없어, 자기가 spawn한 entity만 받는다.
    #[test]
    fn a_client_whose_player_despawned_gets_only_what_it_spawned() {
        let (zones, now) = owned_grid();
        let tick = now / SIM_TICK.as_micros() as u64;
        let mut entities = Entities::new(Vec::new(), INTEREST);
        let gw = peer(100);
        spawn(&mut entities, &zones, (gw, 1), 100.0, 100.0); // id 0
        spawn(&mut entities, &zones, (gw, 2), 100.0, 100.0); // id 1
        node_despawn(&mut entities, &zones, id_only(0), tick);
        spawn(&mut entities, &zones, (gw, 1), 100.0, 100.0); // id 2

        assert_eq!(
            update_to(&mut entities, &zones, 1, (100.0, 100.0), tick),
            [(To::Gw(gw), vec![2])]
        );
    }
}
