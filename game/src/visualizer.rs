//! visualizer 게임: 플레이어는 입력이 가리킨 방향으로 걷는다. 집 둘레 NPC는 배회하고 순회 NPC는 경유지를 따라 걷는다. 몬스터는 쫓는 대상이 없을 때만 사냥터 안을 돌아다닌다. 맵의 막힌 칸으로는 걷지 못한다.
//! 플레이어가 몬스터를 치면 몬스터가 HP를 잃고, 죽으면 잠깐 뒤 사냥터 안에서 되살아난다. 잡은 플레이어는 경험치를 얻는다.

use prost::bytes::Bytes;
use x2::world::{Game, StepOutput, View};

use crate::behavior::{self, Action};
use crate::combat::{self, Attack};
use crate::proto::Player;
use crate::request;

#[cfg(test)]
use crate::{
    combat::{KILL_EXP, REACH, kill},
    map::{START, blocked},
    movement::{NPC_SPEED, SPEED},
    proto::{Direction, MessageContent, Monster, Move, Npc, PlayerInput, message_content::Kind},
};
#[cfg(test)]
use prost::Message;
#[cfg(test)]
use x2::SIM_TICK;

/// 플레이어와 NPC의 가득 찬 HP. 몬스터의 HP는 종류 데이터가 정한다.
pub(crate) const MAX_HP: u32 = 30;
/// 경험치 막대 한 줄을 채우는 경험치
pub(crate) const EXP_SEGMENT: u32 = 100;
/// NPC는 집에서 가로나 세로로 이 칸 수를 넘게 벗어나면 집 쪽으로 돌아선다.
pub(crate) const NPC_ROAM: f32 = 8.0;

pub struct Visualizer;

impl Game for Visualizer {
    type State = Player;

    fn spawn(
        &mut self,
        x: f32,
        y: f32,
        content: Bytes,
        from_client: bool,
        nickname: String,
    ) -> Player {
        request::spawn(x, y, content, from_client, nickname)
    }

    fn input(&mut self, player: &mut Player, content: Bytes) {
        request::input(player, content)
    }

    fn message(&mut self, player: &mut Player, content: Bytes, from_client: bool, tick: u64) {
        request::message(player, content, from_client, tick)
    }

    fn step(
        &mut self,
        id: u32,
        x: &mut f32,
        y: &mut f32,
        player: &mut Player,
        view: &View<Player>,
        out: &mut StepOutput,
    ) {
        if let Some(crate::proto::player::Kind::Item(item)) = &mut player.kind {
            crate::pickup::step(item, *x, *y, view, out);
            return;
        }
        let facing = player.facing();
        if let Some(crate::proto::player::Kind::Projectile(shot)) = &mut player.kind {
            crate::projectile::step(shot, facing, x, y, view, out);
            return;
        }
        let start = (*x, *y);
        let skip = combat::step(id, x, y, player, view, out);
        if player.placing && (*x, *y) == start && (player.hp > 0 || player.is_monster()) {
            combat::settle(id, x, y, player, view);
        }
        if skip {
            return;
        }
        match behavior::decide(id, (*x, *y), player, view) {
            Action::Step(to) => (*x, *y) = to,
            Action::Strike { target, direction } => combat::start(
                player,
                view.tick(),
                Attack::Npc {
                    id,
                    target,
                    direction,
                    out: &mut out.messages,
                },
            ),
            Action::PrepareStrike => combat::start(player, view.tick(), Attack::Monster),
        }
    }
}

/// 난수의 상태 seed를 다음 것으로 바꾼다(xorshift).
pub(crate) fn xorshift(seed: &mut u32) {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::{ATTACK_TICKS, DAMAGE, RESPAWN_TICKS};
    use crate::map::{self, ground_bounds};
    use crate::proto::player::Kind as EntityKind;
    use crate::proto::{Attack, MonsterSpecies};
    use std::collections::HashMap;
    use x2::world::Entity;

    fn damage(id: u32, facing: Direction) -> Bytes {
        combat::damage(id, facing, DAMAGE)
    }

    /// 월드 뷰에 아무도 없을 때 tick의 step
    fn step_alone(game: &mut Visualizer, x: &mut f32, y: &mut f32, player: &mut Player, tick: u64) {
        let nobody = HashMap::new();
        game.step(
            0,
            x,
            y,
            player,
            &View::new(&nobody, tick),
            &mut StepOutput::default(),
        );
    }

    fn walk(game: &mut Visualizer, player: &mut Player, direction: Direction) {
        let input = PlayerInput {
            direction: direction as i32,
        };
        game.input(player, input.encode_to_vec().into());
        step_alone(game, &mut 0.0, &mut 0.0, player, 0);
    }

    /// 플레이어는 걷기 전에는 아래를 보고, 서면 마지막으로 걸은 쪽을 그대로 본다.
    #[test]
    fn a_standing_player_faces_where_it_last_walked() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        assert_eq!(player.facing(), Direction::Down);

        walk(&mut game, &mut player, Direction::Left);
        walk(&mut game, &mut player, Direction::None);
        assert_eq!(player.direction(), Direction::None);
        assert_eq!(player.facing(), Direction::Left);
    }

    /// 문은 아랫줄 양 끝의 기둥만 막고, 가운데 열은 끝까지 지나간다.
    #[test]
    fn a_player_stops_at_solid_tiles_but_walks_through_gates_and_plants() {
        use crate::proto::TileKind::*;

        let map = &*map::MAP;
        let width = map.width as usize;
        let stride = SPEED * SIM_TICK.as_secs_f32();
        for (kind, dx) in [
            Water, Tree, House, Barrel, Rock, Flag, Statue, Stall, Gate, Flower, Tuft, Bush,
        ]
        .into_iter()
        .flat_map(|kind| {
            let width = map.kinds[kind as usize].width as usize;
            let first = if kind == Gate { 0 } else { width - 1 };
            (first..width).map(move |dx| (kind, dx))
        }) {
            let passable = matches!(kind, Flower | Tuft | Bush) || (kind == Gate && dx == 1);
            let picture = &map.kinds[kind as usize];
            let height = picture.height as f32;
            let (cx, cy) = map
                .tiles
                .iter()
                .enumerate()
                .filter(|&(_, &k)| k == kind as u8)
                .map(|(i, _)| ((i % width + dx) as f32, (i / width) as f32))
                .find(|&(x, y)| {
                    y > 0.0
                        && !blocked(x, y - 1.0)
                        && (!passable
                            || (y + height < map.height as f32 && !blocked(x, y + height)))
                })
                .unwrap_or_else(|| panic!("아래에서 걸어갈 {kind:?}가 없다"));
            let start = (cx + 0.5, cy - stride / 2.0);
            let (mut x, mut y) = start;
            let mut game = Visualizer;
            let mut player = game.spawn(x, y, Bytes::new(), true, String::new());
            player.direction = Direction::Up as i32;
            for tick in 0..=(height / stride).ceil() as u64 {
                step_alone(&mut game, &mut x, &mut y, &mut player, tick);
            }
            if passable {
                assert_eq!((x, y.floor()), (start.0, cy + height), "{kind:?}");
            } else {
                assert_eq!((x, y), start, "{kind:?}");
                player.direction = Direction::Right as i32;
                step_alone(&mut game, &mut x, &mut y, &mut player, 10);
                assert_eq!((x, y), (start.0 + stride, start.1), "{kind:?}");
            }
        }
    }

    /// spawn 목록에서 content가 고른 entity들의 위치와 게임 상태
    fn spawned(pick: impl Fn(&Player) -> bool) -> Vec<(f32, f32, Player)> {
        map::spawns()
            .spawns
            .into_iter()
            .map(|s| {
                (
                    s.x,
                    s.y,
                    Visualizer.spawn(s.x, s.y, s.content, false, s.nickname),
                )
            })
            .filter(|(_, _, p)| pick(p))
            .collect()
    }

    fn step(game: &mut Visualizer, (x, y, player): &mut (f32, f32, Player), tick: u64) {
        step_alone(game, x, y, player, tick);
    }

    /// 클라이언트가 보내는 공격 메시지의 내용
    fn attack() -> Bytes {
        MessageContent {
            kind: Some(Kind::Attack(Attack {})),
        }
        .encode_to_vec()
        .into()
    }

    /// spawn 목록처럼 내용으로 만든 첫 사냥터의 몬스터
    fn monster(game: &mut Visualizer) -> Player {
        let content = Player {
            kind: Some(EntityKind::Monster(Monster::default())),
            ..Default::default()
        };
        game.spawn(
            0.0,
            0.0,
            content.encode_to_vec().into(),
            false,
            String::new(),
        )
    }

    #[test]
    fn copied_patrol_continues_its_return_leg_across_the_zone_border() {
        let request = Player {
            kind: Some(EntityKind::Npc(Npc {
                patrol: Some(crate::proto::Patrol {
                    route: 999,
                    next: 999,
                    joining: true,
                }),
                ..Default::default()
            })),
            ..Default::default()
        };
        let mut npc = (
            690.5,
            495.5,
            Visualizer.spawn(
                690.5,
                495.5,
                request.encode_to_vec().into(),
                true,
                String::new(),
            ),
        );
        for tick in 0..100 {
            step(&mut Visualizer, &mut npc, tick);
        }
        assert!(npc.0 < 695.5 && npc.2.direction() == Direction::Left);
        let mut copy = (
            npc.0,
            npc.1,
            Player::decode(npc.2.encode_to_vec().as_slice()).unwrap(),
        );
        for tick in 100..2070 {
            step(&mut Visualizer, &mut npc, tick);
            step(&mut Visualizer, &mut copy, tick);
            assert_eq!(copy, npc);
        }
        assert!(copy.0 < 500.0 && copy.1 == 495.5);
    }

    #[test]
    fn protobuf_round_trip_and_local_step_keep_nickname_and_sprite() {
        let content = Player {
            nickname: "untrusted".into(),
            sprite: u32::MAX,
            ..Default::default()
        };
        let player = Visualizer.spawn(
            495.,
            495.,
            content.encode_to_vec().into(),
            true,
            "새봄".into(),
        );
        let mut next = (
            495.,
            495.,
            Player::decode(player.encode_to_vec().as_slice()).unwrap(),
        );
        step(&mut Visualizer, &mut next, 2);
        assert_eq!(next.2.nickname, "새봄");
        assert_eq!(next.2.sprite, u32::MAX);
    }

    /// 플레이어, NPC, 몬스터 모두 HP가 찬 채로 생긴다.
    #[test]
    fn every_entity_spawns_with_full_hp() {
        assert_eq!(
            Visualizer
                .spawn(0.0, 0.0, Bytes::new(), true, String::new())
                .hp,
            MAX_HP
        );
        for (x, y, p) in spawned(|_| true) {
            assert_eq!(p.hp, p.max_hp(), "({x}, {y})");
        }
    }

    /// 클라이언트의 spawn 요청은 내용이 비었거나 NPC가 아니면, 무엇을 적었든 경험치 0인, 아래를 보고 서 있는 플레이어를 만든다.
    #[test]
    fn a_client_spawn_without_an_npc_makes_a_fresh_player() {
        let content = Player {
            exp: 99,
            kind: Some(EntityKind::Monster(Monster::default())),
            ..Default::default()
        };
        for content in [Bytes::new(), content.encode_to_vec().into()] {
            let player = Visualizer.spawn(0.0, 0.0, content, true, String::new());
            assert_eq!(player.exp, 0);
            assert_eq!(player.kind, None);
            assert_eq!(player.facing(), Direction::Down);
            assert_eq!(player.hp, MAX_HP);
        }
    }

    /// 클라이언트의 spawn 요청이 NPC를 가지면 spawn 위치가 집인 NPC를 만든다. 내용에 적힌 집과 경험치는 읽지 않는다.
    /// 자리가 다른 NPC는 다르게 돌아다닌다.
    #[test]
    fn a_client_spawn_with_an_npc_makes_an_npc_at_home_whatever_else_it_carries() {
        let content = Player {
            kind: Some(EntityKind::Npc(Npc {
                home_x: 1.0,
                home_y: 2.0,
                ticks: 7,
                seed: 3,
                patrol: None,
            })),
            exp: 99,
            ..Default::default()
        };
        let at = |x, y| Visualizer.spawn(x, y, content.encode_to_vec().into(), true, String::new());
        let (a, b) = (at(400.5, 600.0), at(401.0, 600.0));
        let Some(EntityKind::Npc(npc)) = a.kind else {
            panic!("expected NPC")
        };
        assert_eq!((npc.home_x, npc.home_y, npc.ticks), (400.5, 600.0, 0));
        assert_eq!(a.exp, 0);
        assert_eq!(a.hp, MAX_HP);
        let Some(EntityKind::Npc(other)) = b.kind else {
            panic!("expected NPC")
        };
        assert_ne!(npc.seed, other.seed);
    }

    /// 공격을 시작한 tick에, 보는 쪽 앞의 닿는 범위 안에서 살아 있는 몬스터마다 때린 플레이어의 id를 실은 피해 메시지를 하나 보낸다.
    /// 등 뒤, 닿지 않는 거리, 죽은 몬스터, NPC는 맞지 않고, 공격이 이어지는 다음 tick에는 다시 치지 않는다.
    #[test]
    fn an_attack_damages_living_monsters_in_front_within_reach() {
        let mut game = Visualizer;
        let mut player = game.spawn(500.0, 400.0, Bytes::new(), true, String::new());
        walk(&mut game, &mut player, Direction::Right);
        walk(&mut game, &mut player, Direction::None);
        game.message(&mut player, attack(), true, 100);
        let mut dead = monster(&mut game);
        dead.hp = 0;
        let npc = Player {
            kind: Some(EntityKind::Npc(Npc::default())),
            hp: MAX_HP,
            ..Default::default()
        };
        let world = HashMap::from([
            (1, Entity::new(500.0, 400.0, player.clone())),
            (2, Entity::new(501.5, 400.5, monster(&mut game))),
            (3, Entity::new(499.0, 400.0, monster(&mut game))),
            (
                4,
                Entity::new(500.0 + REACH + 0.5, 400.0, monster(&mut game)),
            ),
            (5, Entity::new(501.0, 400.0, dead)),
            (6, Entity::new(501.0, 399.5, npc)),
        ]);
        let mut hits = |tick| {
            let mut out = StepOutput::default();
            game.step(
                1,
                &mut 500.0,
                &mut 400.0,
                &mut player.clone(),
                &View::new(&world, tick),
                &mut out,
            );
            out.messages
        };

        assert_eq!(hits(100), vec![(2, damage(1, Direction::Right))]);
        assert_eq!(hits(101), vec![]);
    }

    #[test]
    fn a_ticks_damage_precedes_healing_regardless_of_arrival_order() {
        let heal = Bytes::from(
            MessageContent {
                kind: Some(Kind::Heal(crate::proto::Heal {})),
            }
            .encode_to_vec(),
        );
        let hit = damage(1, Direction::Right);
        for (initial, expected) in [(10, 0), (MAX_HP, MAX_HP)] {
            for messages in [[&heal, &hit], [&hit, &heal]] {
                let mut player = Player {
                    hp: initial,
                    ..Default::default()
                };
                for message in messages {
                    Visualizer.message(&mut player, message.clone(), false, 100);
                }
                step_alone(&mut Visualizer, &mut 32., &mut 40., &mut player, 100);
                assert_eq!(player.hp, expected);
            }
        }
    }

    #[test]
    fn a_hit_player_takes_no_more_damage_until_the_end_tick() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        game.message(&mut player, damage(1, Direction::Right), false, 100);
        assert_eq!(player.hp, MAX_HP - DAMAGE);

        for tick in [100, 119] {
            game.message(&mut player, damage(2, Direction::Right), false, tick);
            assert_eq!(player.hp, MAX_HP - DAMAGE, "tick {tick}");
        }
        game.message(&mut player, damage(2, Direction::Right), false, 120);
        assert_eq!(player.hp, MAX_HP - 2 * DAMAGE);
    }

    #[test]
    fn monsters_and_npcs_take_consecutive_hits() {
        let mut game = Visualizer;
        let npc = Player {
            kind: Some(EntityKind::Npc(Npc::default())),
            ..Default::default()
        };
        let npc = game.spawn(0.0, 0.0, npc.encode_to_vec().into(), true, String::new());
        for mut target in [monster(&mut game), npc] {
            game.message(&mut target, damage(1, Direction::Right), false, 100);
            game.message(&mut target, damage(2, Direction::Right), false, 100);
            assert_eq!(target.hp, MAX_HP - 2 * DAMAGE);
        }
    }

    /// 사냥터 밖에서 죽은 몬스터도 죽은 자리에서 기다린 뒤 자기 사냥터 안에서 되살아난다.
    #[test]
    fn a_monster_dies_at_zero_hp_and_respawns_full_in_its_ground() {
        let mut game = Visualizer;
        let mut monster = (ground_bounds(0).2 + 1.0, 400.0, monster(&mut game));
        while monster.2.hp > 0 {
            game.message(&mut monster.2, damage(1, Direction::Right), false, 100);
        }
        game.message(&mut monster.2, damage(1, Direction::Right), false, 101);
        let dead = monster.clone();
        for tick in 100..100 + RESPAWN_TICKS {
            step(&mut game, &mut monster, tick);
            assert_eq!(monster, dead, "tick {tick}");
        }

        step(&mut game, &mut monster, 100 + RESPAWN_TICKS);
        assert_eq!(monster.2.hp, 0);
        step(&mut game, &mut monster, 101 + RESPAWN_TICKS);
        let (x0, y0, x1, y1) = ground_bounds(0);
        assert_eq!(monster.2.hp, MAX_HP);
        assert!((x0..=x1).contains(&monster.0) && (y0..=y1).contains(&monster.1));
        assert_eq!(monster.2.monster().unwrap().target, None);
    }

    #[test]
    fn monster_reviving_during_knockback_stays_clear_of_the_landing() {
        let (x, y, _, _) = ground_bounds(0);
        let mut reviving = monster(&mut Visualizer);
        reviving.hp = 0;
        let mut knocked = monster(&mut Visualizer);
        knocked.placing = false;
        knocked.attack_hit_at = Some(110);
        Visualizer.message(&mut knocked, damage(7, Direction::Left), false, 109);

        let mut pair = [(x, y, reviving), (x + 1.5, y, knocked)];
        step_pair(&mut pair, 109);
        assert_eq!(pair[1].0, x + 0.5);
        for tick in 109..=111 {
            if pair[0].2.hp > 0 {
                break;
            }
            step_pair(&mut pair, tick + 1);
        }
        let [(rx, ry, revived), (kx, ky, _)] = pair;
        assert_eq!(revived.hp, MAX_HP);
        assert!((rx - kx).abs().max((ry - ky).abs()) >= 1.);
    }

    #[test]
    fn departing_corpse_leaves_its_spot_free_for_revival() {
        let (x, y, _, _) = ground_bounds(0);
        let mut reviving = monster(&mut Visualizer);
        reviving.hp = 0;
        let mut departing = reviving.clone();
        departing.placing = false;
        let mut pair = [(x + 1., y, departing), (x + 1., y, reviving)];
        step_pair(&mut pair, 109);
        assert_ne!((pair[0].0, pair[0].1), (x + 1., y));
        assert_eq!((pair[1].0, pair[1].1, pair[1].2.hp), (x + 1., y, MAX_HP));
    }

    #[test]
    fn monsters_respawning_together_settle_apart() {
        let mut pair = [(); 2].map(|_| {
            (
                20.,
                40.,
                Player {
                    kind: Some(EntityKind::Monster(Monster {
                        seed: 7,
                        ..Default::default()
                    })),
                    ..Default::default()
                },
            )
        });
        for tick in 100..=104 {
            step_pair(&mut pair, tick);
            if pair.iter().all(|(_, _, p)| p.hp > 0) {
                break;
            }
        }
        let [(x, y, a), (ox, oy, b)] = pair;
        assert_eq!((a.hp, b.hp), (MAX_HP, MAX_HP));
        assert!(!a.placing && !b.placing);
        assert!((x - ox).abs().max((y - oy).abs()) >= 1.);
    }

    #[test]
    fn a_crowded_ground_defers_respawn_and_rewards_only_the_death_tick() {
        let (x0, y0, x1, y1) = ground_bounds(7);
        let mut crowd = HashMap::new();
        for x in x0 as u32..=x1 as u32 {
            for y in y0 as u32..=y1 as u32 {
                let player = Player {
                    hp: MAX_HP,
                    ..Default::default()
                };
                crowd.insert(x * 1000 + y, Entity::new(x as f32, y as f32, player));
            }
        }
        let mut boss = spawned(|p| p.monster().is_some_and(|m| m.ground == 7))
            .pop()
            .unwrap();
        boss.2.hp = 1;
        Visualizer.message(&mut boss.2, damage(7, Direction::Right), false, 100);
        let due = boss.2.respawn_at;
        let mut first_attempt = None;
        let mut retried_elsewhere = false;
        for tick in 100..=due + 4 {
            let mut out = StepOutput::default();
            Visualizer.step(
                0,
                &mut boss.0,
                &mut boss.1,
                &mut boss.2,
                &View::new(&crowd, tick),
                &mut out,
            );
            if tick == 100 {
                assert_eq!(out.messages, [(7, kill())]);
                assert_eq!(
                    out.spawns,
                    [(boss.0, boss.1, crate::pickup::drop_content())]
                );
            } else {
                assert!(out.messages.is_empty() && out.spawns.is_empty());
            }
            assert_eq!(boss.2.hp, 0, "tick {tick}");
            if tick >= due {
                let at = (boss.0, boss.1);
                retried_elsewhere |= *first_attempt.get_or_insert(at) != at;
            }
        }
        assert!(retried_elsewhere);
        for tick in due + 5..=due + 7 {
            step(&mut Visualizer, &mut boss, tick);
            if boss.2.hp > 0 {
                break;
            }
        }
        assert_eq!(boss.2.hp, 300);
        assert!((x0..=x1).contains(&boss.0) && (y0..=y1).contains(&boss.1));
    }

    /// Space를 연달아 눌러도 공격이 끝나기 전에 닿은 공격은 무시하고, 끝난 tick부터 다시 공격한다.
    #[test]
    fn attack_messages_before_the_attack_ends_are_ignored() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());

        game.message(&mut player, attack(), true, 100);
        assert_eq!(player.attack_hit_at, Some(100));

        game.message(&mut player, attack(), true, 100 + ATTACK_TICKS - 1);
        assert_eq!(player.attack_hit_at, Some(100));

        game.message(&mut player, attack(), true, 100 + ATTACK_TICKS);
        assert_eq!(player.attack_hit_at, Some(100 + ATTACK_TICKS));
    }

    /// 클라이언트는 공격 메시지와 NPC의 이동 메시지만 보낼 수 있다. 클라이언트가 보낸 피해와 결과 메시지는 버려 HP도 경험치도 그대로다.
    /// 이동 메시지는 클라이언트가 보낸 것만 NPC의 집을 바꾼다.
    #[test]
    fn a_client_can_send_only_attacks_and_npc_moves() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        game.message(&mut player, damage(7, Direction::Right), true, 100);
        game.message(&mut player, kill(), true, 100);
        assert_eq!((player.hp, player.exp), (MAX_HP, 0));

        game.message(&mut player, attack(), true, 100);
        assert_eq!(player.attack_hit_at, Some(100));

        let mut npc = game.spawn(10.0, 20.0, npc_request(), true, String::new());
        game.message(&mut npc, move_to(30.0, 40.0), false, 100);
        assert_eq!(home(&npc), (10.0, 20.0));
        game.message(&mut npc, move_to(30.0, 40.0), true, 100);
        assert_eq!(home(&npc), (30.0, 40.0));
    }

    fn npc_request() -> Bytes {
        Player {
            kind: Some(EntityKind::Npc(Npc::default())),
            ..Default::default()
        }
        .encode_to_vec()
        .into()
    }

    /// 클라이언트가 NPC에게 보내는 이동 메시지의 내용
    fn move_to(x: f32, y: f32) -> Bytes {
        MessageContent {
            kind: Some(Kind::Move(Move { x, y })),
        }
        .encode_to_vec()
        .into()
    }

    fn home(player: &Player) -> (f32, f32) {
        let Some(EntityKind::Npc(npc)) = &player.kind else {
            panic!("expected NPC")
        };
        (npc.home_x, npc.home_y)
    }

    /// 이동 메시지를 받은 NPC는 새 집 둘레에 닿을 때까지 서지 않고 걷고, 닿은 뒤에는 그 둘레에서 돌아다닌다.
    /// 둘레를 한 걸음 넘으면 다음 tick에 돌아선다. 첫 사냥터 안은 막힌 칸이 없어 곧게 걷는다.
    #[test]
    fn a_moved_npc_walks_to_its_new_home_without_standing_and_roams_there() {
        let stride = NPC_SPEED * SIM_TICK.as_secs_f32();
        let mut game = Visualizer;
        let mut npc = (
            472.0,
            372.0,
            game.spawn(472.0, 372.0, npc_request(), true, String::new()),
        );
        game.message(&mut npc.2, move_to(528.0, 418.0), true, 0);
        let away = |npc: &(f32, f32, Player)| (528.0 - npc.0).abs().max((418.0 - npc.1).abs());
        let mut tick = 0;
        while away(&npc) > NPC_ROAM {
            let before = (npc.0, npc.1);
            step(&mut game, &mut npc, tick);
            assert_ne!((npc.0, npc.1), before, "tick {tick}에 섰다");
            tick += 1;
            assert!(tick < 2000, "{npc:?}");
        }
        for tick in tick..tick + 5000 {
            step(&mut game, &mut npc, tick);
            assert!(away(&npc) <= NPC_ROAM + stride, "tick {tick}: {npc:?}");
        }
    }

    /// 집 쪽 걸음이 막힌 칸이면 다른 축으로 집 쪽에 비켜 걷고, 막힌 칸을 지날 때까지 그쪽을 이어 간다.
    /// 다른 축으로 남은 거리가 비키는 걸음보다 작아도 위아래로 떨지 않고 막힌 칸을 지난다.
    #[test]
    fn an_npc_steps_aside_when_the_way_home_is_blocked() {
        let stride = NPC_SPEED * SIM_TICK.as_secs_f32();
        // 오른쪽 칸이 막혔고 위와 아래 칸, 오른쪽 위와 오른쪽 아래 칸은 열린 칸
        let (cx, cy) = (1..999)
            .flat_map(|y| (0..999).map(move |x| (x as f32, y as f32)))
            .find(|&(x, y)| {
                !blocked(x + 0.5, y + 0.5)
                    && blocked(x + 1.5, y + 0.5)
                    && [(0.5, 1.5), (0.5, -0.5), (1.5, 1.5), (1.5, -0.5)]
                        .iter()
                        .all(|&(dx, dy)| !blocked(x + dx, y + dy))
            })
            .unwrap();
        let mut game = Visualizer;
        for (home_dy, walks_up) in [(5.0, true), (-5.0, false), (0.05, true), (-0.05, false)] {
            let mut npc = (
                cx + 1.0 - stride / 2.0,
                cy + 0.5,
                game.spawn(cx, cy, npc_request(), true, String::new()),
            );
            game.message(&mut npc.2, move_to(cx + 50.0, cy + 0.5 + home_dy), true, 0);
            let x = npc.0;
            step(&mut game, &mut npc, 0);
            assert_eq!(npc.0, x);
            assert_eq!(npc.1 > cy + 0.5, walks_up, "{home_dy}: {npc:?}");
            for tick in 1..20 {
                step(&mut game, &mut npc, tick);
            }
            assert!(npc.0 > cx + 1.0, "{home_dy}: {npc:?}");
        }
    }

    /// 막힌 칸 앞에서 비키는 쪽에 다른 NPC가 있으면 반대쪽으로 비켜, 서로 길을 막은 채 서지 않는다.
    #[test]
    fn npcs_blocking_each_other_at_a_blocked_tile_both_pass() {
        let stride = NPC_SPEED * SIM_TICK.as_secs_f32();
        let (cx, cy) = (1..999)
            .flat_map(|y| (0..999).map(move |x| (x as f32, y as f32)))
            .find(|&(x, y)| {
                !blocked(x + 0.5, y + 0.5)
                    && blocked(x + 1.5, y + 0.5)
                    && [
                        (0.5, 1.5),
                        (0.5, -0.5),
                        (1.5, 1.5),
                        (1.5, -0.5),
                        (2.5, 1.5),
                        (2.5, -0.5),
                    ]
                    .iter()
                    .all(|&(dx, dy)| !blocked(x + dx, y + dy))
            })
            .unwrap();
        let npc = |x: f32, y: f32| {
            let mut npc = (
                x,
                y,
                Visualizer.spawn(x, y, npc_request(), true, String::new()),
            );
            Visualizer.message(&mut npc.2, move_to(cx + 50.0, cy + 1.5), true, 0);
            npc
        };
        // 아래 NPC는 위로 비키려 하고, 위 NPC는 오른쪽으로 가려 하지만 서로가 그 앞에 있다.
        let mut pair = [
            npc(cx + 1.0 - stride / 2.0, cy + 0.5),
            npc(cx + 0.7 - stride / 2.0, cy + 1.3),
        ];
        for tick in 1..60 {
            step_pair(&mut pair, tick);
        }
        assert!(pair.iter().all(|npc| npc.0 > cx + 1.0), "{pair:?}");
    }

    /// 몬스터는 HP가 0이 되는 tick에 마지막 한 대를 때린 플레이어에게만 결과 메시지를 한 번 보내고, 그 플레이어가 경험치를 얻는다.
    /// 경험치는 플레이어가 죽고 되살아나도 그대로다.
    #[test]
    fn the_player_landing_the_last_hit_gains_exp_once_per_monster() {
        let mut game = Visualizer;
        let mut monster = (500.0, 400.0, monster(&mut game));
        game.message(&mut monster.2, damage(7, Direction::Right), false, 100);
        game.message(&mut monster.2, damage(7, Direction::Right), false, 100);
        game.message(&mut monster.2, damage(8, Direction::Right), false, 101);
        let mut sent = Vec::new();
        for tick in 101..200 {
            sent.extend(step_among(&mut game, 3, &mut monster, &[], tick));
        }
        assert_eq!(sent.len(), 1, "{sent:?}");
        let (to, content) = sent.remove(0);
        assert_eq!(to, 8);

        let mut player = (
            520.0,
            400.0,
            game.spawn(520.0, 400.0, Bytes::new(), true, String::new()),
        );
        game.message(&mut player.2, content, false, 102);
        assert_eq!(player.2.exp, KILL_EXP);
        player.2.hp = DAMAGE;
        game.message(&mut player.2, damage(3, Direction::Right), false, 103);
        for tick in 103..=103 + RESPAWN_TICKS {
            step_among(&mut game, 8, &mut player, &[], tick);
        }
        assert_eq!(player.2.hp, MAX_HP);
        assert_eq!(player.2.exp, KILL_EXP);
    }

    fn dropped_item() -> Player {
        let world = HashMap::new();
        let mut target = monster(&mut Visualizer);
        target.hp = 1;
        Visualizer.message(&mut target, damage(7, Direction::Right), false, 100);
        let mut out = StepOutput::default();
        let (mut x, mut y) = (32., 40.);
        for tick in 100..=101 {
            Visualizer.step(
                2,
                &mut x,
                &mut y,
                &mut target,
                &View::new(&world, tick),
                &mut out,
            );
        }
        let [(x, y, content)] = &out.spawns[..] else {
            panic!("expected one drop")
        };
        assert_eq!((*x, *y), (32., 40.));
        Visualizer.spawn(*x, *y, content.clone(), false, String::new())
    }

    #[test]
    fn an_unclaimed_drop_disappears_on_its_600th_tick() {
        let mut item = dropped_item();
        let world = HashMap::from([(
            3,
            Entity::new(
                32.51,
                40.,
                Player {
                    hp: 30,
                    ..Player::default()
                },
            ),
        )]);
        let mut out = StepOutput::default();
        for elapsed in 1..=600 {
            Visualizer.step(
                7,
                &mut 32.,
                &mut 40.,
                &mut item,
                &View::new(&world, 100 + elapsed),
                &mut out,
            );
            assert_eq!(out.despawn, elapsed == 600);
            assert!(out.messages.is_empty());
        }
    }

    #[test]
    fn a_drop_heals_only_the_nearest_living_player_breaking_ties_by_id() {
        let player = Player {
            hp: 14,
            ..Player::default()
        };
        for (x, expected, hp_after) in [(32.25, 9, 24), (32.5, 3, 30)] {
            let other = Player {
                hp: 25,
                ..Player::default()
            };
            let world = HashMap::from([
                (9, Entity::new(x, 40., player.clone())),
                (3, Entity::new(31.5, 40., other.clone())),
                (1, Entity::new(32., 40., Player::default())),
                (4, Entity::new(32., 40., monster(&mut Visualizer))),
            ]);
            let mut out = StepOutput::default();
            Visualizer.step(
                7,
                &mut 32.,
                &mut 40.,
                &mut dropped_item(),
                &View::new(&world, 102),
                &mut out,
            );
            assert!(out.despawn);
            let [(id, message)] = &out.messages[..] else {
                panic!("expected one pickup")
            };
            assert_eq!(*id, expected);
            let mut recipient = if *id == 9 { player.clone() } else { other };
            Visualizer.message(&mut recipient, message.clone(), false, 103);
            step_alone(&mut Visualizer, &mut 32., &mut 40., &mut recipient, 103);
            assert_eq!(recipient.hp, hp_after);
        }
    }

    #[test]
    fn a_monster_cannot_keep_a_roaming_npc_outside_its_home_range() {
        let mut game = Visualizer;
        let request = Player {
            kind: Some(EntityKind::Npc(Npc::default())),
            ..Default::default()
        };
        let mut npc = (
            509.0,
            400.0,
            game.spawn(
                500.0,
                400.0,
                request.encode_to_vec().into(),
                true,
                String::new(),
            ),
        );
        let nearby = [(3, 510.0, 400.0, monster(&mut game))];
        let sent = step_among(&mut game, 2, &mut npc, &nearby, 100);
        assert!(sent.is_empty());
        assert!(npc.0 < 509.0);
    }

    #[test]
    fn npc_approaches_the_nearest_living_monster_and_earns_the_last_hit() {
        let mut game = Visualizer;
        let request = Player {
            kind: Some(EntityKind::Npc(Npc::default())),
            ..Default::default()
        };
        let mut npc = (
            500.0,
            400.0,
            game.spawn(
                500.0,
                400.0,
                request.encode_to_vec().into(),
                true,
                String::new(),
            ),
        );
        let mut prey = (504.0, 400.0, monster(&mut game));
        let other = prey.2.clone();
        let dead = Player {
            hp: 0,
            ..other.clone()
        };
        game.message(&mut prey.2, damage(7, Direction::Right), false, 1);
        let mut hits = 0;
        for tick in 2..100 {
            let seen = [
                (8, 495.0, 400.0, other.clone()),
                (9, 499.0, 400.0, dead.clone()),
                (3, prey.0, prey.1, prey.2.clone()),
            ];
            for (target, hit) in step_among(&mut game, 2, &mut npc, &seen, tick) {
                assert_eq!(target, 3);
                assert!(npc.0 > 500.0 && prey.0 - npc.0 <= 2.0);
                assert_eq!(npc.2.facing(), Direction::Right);
                game.message(&mut prey.2, hit, false, tick + 1);
                hits += 1;
                let old_x = prey.0;
                let sent = step_among(
                    &mut game,
                    3,
                    &mut prey,
                    &[(2, npc.0, npc.1, npc.2.clone())],
                    tick + 1,
                );
                if hits == 1 {
                    assert_eq!(prey.2.monster().unwrap().target, Some(2));
                    assert!(prey.0 < old_x);
                } else {
                    assert_eq!(prey.2.hp, 0);
                    assert_eq!(sent, [(2, kill())]);
                    step(&mut game, &mut prey, tick + 1 + RESPAWN_TICKS);
                    step(&mut game, &mut prey, tick + 2 + RESPAWN_TICKS);
                    let (x0, y0, x1, y1) = ground_bounds(0);
                    assert_eq!(prey.2.hp, MAX_HP);
                    assert!((x0..=x1).contains(&prey.0) && (y0..=y1).contains(&prey.1));
                    return;
                }
            }
        }
        panic!("NPC did not finish the fight");
    }

    #[test]
    fn a_lone_monster_can_hit_back_between_npc_attacks() {
        let mut game = Visualizer;
        let request = Player {
            kind: Some(EntityKind::Npc(Npc::default())),
            ..Default::default()
        };
        let mut npc = (
            500.0,
            400.0,
            game.spawn(
                500.0,
                400.0,
                request.encode_to_vec().into(),
                true,
                String::new(),
            ),
        );
        let mut prey = (501.25, 400.0, monster(&mut game));
        for tick in 1..60 {
            let seen = [
                (2, npc.0, npc.1, npc.2.clone()),
                (3, prey.0, prey.1, prey.2.clone()),
            ];
            let attacks = step_among(&mut game, 2, &mut npc, &seen, tick);
            let replies = step_among(&mut game, 3, &mut prey, &seen, tick);
            for (target, hit) in attacks {
                assert_eq!(target, 3);
                game.message(&mut prey.2, hit, false, tick + 1);
            }
            for (target, hit) in replies {
                assert_eq!(target, 2);
                game.message(&mut npc.2, hit, false, tick + 1);
            }
            if npc.2.hp < MAX_HP {
                return;
            }
        }
        panic!("monster never damaged its attacker");
    }

    #[test]
    fn a_dead_npc_respawns_on_open_ground_near_home_after_handoff() {
        let (hx, hy) = (506.5, 500.5);
        let request = Player {
            kind: Some(EntityKind::Npc(Npc::default())),
            ..Default::default()
        };
        let mut npc = (
            hx,
            hy,
            Visualizer.spawn(hx, hy, request.encode_to_vec().into(), true, String::new()),
        );
        for death in (100..).step_by(RESPAWN_TICKS as usize + 1).take(24) {
            for _ in 0..MAX_HP.div_ceil(DAMAGE) {
                Visualizer.message(&mut npc.2, damage(3, Direction::Right), false, death);
            }
            let corpse = (npc.0, npc.1);
            for tick in death..death + RESPAWN_TICKS {
                step(&mut Visualizer, &mut npc, tick);
                assert_eq!((npc.0, npc.1, npc.2.hp), (corpse.0, corpse.1, 0));
            }
            let state = npc.2.encode_to_vec();
            let mut copy = (npc.0, npc.1, Player::decode(&state[..]).unwrap());
            step(&mut Visualizer, &mut npc, death + RESPAWN_TICKS);
            step(&mut Visualizer, &mut copy, death + RESPAWN_TICKS);
            assert_eq!(copy, npc);
            assert_eq!(npc.2.hp, MAX_HP);
            assert!((npc.0 - hx).abs().max((npc.1 - hy).abs()) <= NPC_ROAM);
            assert!(!blocked(npc.0, npc.1));
            assert_ne!((npc.0, npc.1), corpse);
        }
    }

    /// 마을에서 걷는 NPC는 막힌 칸에 들어가지 않는다.
    #[test]
    fn village_npcs_roam_without_entering_blocked_tiles() {
        let mut game = Visualizer;
        for mut npc in spawned(|p| p.is_npc()) {
            let start = (npc.0, npc.1);
            let mut moved = false;
            for tick in 0..5000 {
                step(&mut game, &mut npc, tick);
                assert!(!blocked(npc.0, npc.1), "{start:?}, tick {tick}: {npc:?}");
                moved |= (npc.0, npc.1) != start;
            }
            assert!(moved, "{start:?}의 NPC가 움직이지 않았다");
        }
    }

    /// 맞지 않은 몬스터는 자기 사냥터 안에서만 돌아다닌다.
    #[test]
    fn unprovoked_monsters_never_leave_their_hunting_ground() {
        let mut game = Visualizer;
        let monsters = spawned(|p| p.is_monster());
        assert!(!monsters.is_empty());
        for mut monster in monsters {
            let (x0, y0, x1, y1) = ground_bounds(monster.2.monster().unwrap().ground);
            let start = (monster.0, monster.1);
            let mut moved = false;
            for tick in 0..20000 {
                let (x, y) = (monster.0, monster.1);
                assert!(
                    (x0..=x1).contains(&x) && (y0..=y1).contains(&y),
                    "tick {tick}: ({x}, {y})가 사냥터 ({x0}, {y0})-({x1}, {y1}) 밖이다"
                );
                moved |= (x, y) != start;
                step(&mut game, &mut monster, tick);
            }
            assert!(moved, "{start:?}의 몬스터가 움직이지 않았다");
        }
    }

    /// 권한 node가 바뀌면 새 node는 Update로 받은 위치와 게임 상태에서 이어 간다. 죽은 몬스터는 같은 자리에서 되살아난다.
    #[test]
    fn monster_walk_continues_from_a_copied_game_state() {
        let mut old = Visualizer;
        let mut monster = spawned(|p| p.is_monster()).remove(0);
        for tick in 0..300 {
            step(&mut old, &mut monster, tick);
        }
        while monster.2.hp > 0 {
            old.message(&mut monster.2, damage(1, Direction::Right), false, 300);
        }
        let mut new = Visualizer;
        let state = monster.2.encode_to_vec();
        let mut copy = (monster.0, monster.1, Player::decode(&state[..]).unwrap());
        for tick in 300..3300 {
            step(&mut old, &mut monster, tick);
            step(&mut new, &mut copy, tick);
            assert_eq!(copy, monster);
        }
    }

    /// others가 서 있는 월드 뷰에서 id인 entity의 tick의 step. 보낸 entity 메시지를 돌려준다.
    fn step_among(
        game: &mut Visualizer,
        id: u32,
        (x, y, player): &mut (f32, f32, Player),
        others: &[(u32, f32, f32, Player)],
        tick: u64,
    ) -> Vec<(u32, Bytes)> {
        let mut world: HashMap<u32, Entity<Player>> = others
            .iter()
            .map(|&(id, x, y, ref p)| (id, Entity::new(x, y, p.clone())))
            .collect();
        world.insert(id, Entity::new(*x, *y, player.clone()));
        let mut out = StepOutput::default();
        game.step(id, x, y, player, &View::new(&world, tick), &mut out);
        out.messages
    }

    #[test]
    fn world_boss_hits_players_within_four_tiles_after_preparing() {
        let mut bosses = spawned(|p| p.monster().is_some_and(|m| m.ground == 7));
        let [boss] = bosses.as_mut_slice() else {
            panic!("expected one boss in hunting ground 7")
        };
        assert_eq!(boss.2.hp, 300);
        let players = [(1, 4., 0.), (2, -3., 2.), (3, 3., 3.)].map(|(id, dx, dy)| {
            (
                id,
                boss.0 + dx,
                boss.1 + dy,
                Player {
                    hp: MAX_HP,
                    ..Default::default()
                },
            )
        });
        assert!(step_among(&mut Visualizer, 8, boss, &players, 100).is_empty());
        assert_eq!(boss.2.attack_hit_at, Some(120));
        let mut hits: Vec<_> = step_among(&mut Visualizer, 8, boss, &players, 120)
            .into_iter()
            .map(
                |(id, bytes)| match MessageContent::decode(bytes).unwrap().kind {
                    Some(Kind::Damage(damage)) => (id, damage.amount),
                    other => panic!("expected boss damage, got {other:?}"),
                },
            )
            .collect();
        hits.sort_unstable();
        assert_eq!(hits, [(1, 10), (2, 10)]);
    }

    #[test]
    fn area_attack_hits_each_living_player_in_the_circle_at_contact() {
        let mut game = Visualizer;
        let mut caster = (500., 400., monster(&mut game));
        let Some(EntityKind::Monster(m)) = &mut caster.2.kind else {
            unreachable!()
        };
        m.species = MonsterSpecies::Area as i32;
        let alive = Player {
            hp: MAX_HP,
            ..Default::default()
        };
        let others = [
            (1, 502.5, 400., alive.clone()),
            (2, 498., 401., alive.clone()),
            (3, 502., 402., alive.clone()),
            (4, 500., 400., Player::default()),
            (
                5,
                500.,
                401.5,
                Player {
                    kind: Some(EntityKind::Npc(Npc::default())),
                    ..alive
                },
            ),
        ];
        assert!(step_among(&mut game, 8, &mut caster, &others, 100).is_empty());
        assert_eq!(caster.2.attack_hit_at, Some(120));
        let mut ids: Vec<_> = step_among(&mut game, 8, &mut caster, &others, 120)
            .into_iter()
            .map(|(id, bytes)| {
                assert!(matches!(
                    MessageContent::decode(bytes).unwrap().kind,
                    Some(Kind::Damage(_))
                ));
                id
            })
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, [1, 2]);
    }

    #[test]
    fn ranged_projectile_hits_the_first_living_player_or_expires_after_five_tiles() {
        let mut game = Visualizer;
        let alive = Player {
            hp: MAX_HP,
            ..Default::default()
        };
        let (mut x, mut y, mut caster) = (500., 400., monster(&mut game));
        let Some(EntityKind::Monster(m)) = &mut caster.kind else {
            unreachable!()
        };
        m.species = MonsterSpecies::Ranged as i32;
        let mut others = HashMap::from([(1, Entity::new(505., 400., alive.clone()))]);
        let mut out = StepOutput::default();
        for tick in [100, 110] {
            game.step(
                8,
                &mut x,
                &mut y,
                &mut caster,
                &View::new(&others, tick),
                &mut out,
            );
        }
        assert!(out.messages.is_empty());
        let [(sx, sy, content)] = out.spawns.as_slice() else {
            panic!("expected one projectile")
        };
        assert_eq!((*sx, *sy), (500., 400.));
        others.insert(1, Entity::new(505., 401., alive.clone()));
        others.insert(2, Entity::new(501., 400., Player::default()));
        others.insert(3, Entity::new(505.6, 400., alive.clone()));
        for intercept in [false, true] {
            if intercept {
                others.insert(4, Entity::new(502., 400., alive.clone()));
                others.insert(5, Entity::new(502.2, 400., alive.clone()));
            }
            let (mut x, mut y) = (*sx, *sy);
            let mut shot = game.spawn(x, y, content.clone(), false, String::new());
            let last = if intercept { 3 } else { 10 };
            for i in 1..=last {
                let mut output = StepOutput::default();
                game.step(
                    9,
                    &mut x,
                    &mut y,
                    &mut shot,
                    &View::new(&others, 110 + i),
                    &mut output,
                );
                assert_eq!(output.despawn, i == last);
                if i == last && intercept {
                    assert_eq!(output.messages, [(4, damage(8, Direction::Right))]);
                } else {
                    assert!(output.messages.is_empty());
                    assert_eq!((x, y), (500. + i as f32 * 0.5, 400.));
                }
            }
        }
    }

    #[test]
    fn player_stops_at_a_live_npc_but_can_walk_around_it_and_out_of_overlap() {
        let npc = Player {
            hp: MAX_HP,
            kind: Some(EntityKind::Npc(Npc::default())),
            ..Default::default()
        };
        let others = [(2, 501.0, 400.0, npc)];
        let mut player = (
            500.0,
            400.0,
            Player {
                hp: MAX_HP,
                ..Default::default()
            },
        );
        let mut tick = 0;
        let mut walk = |p: &mut (f32, f32, Player), direction, ticks| {
            p.2.direction = direction as i32;
            for _ in 0..ticks {
                tick += 1;
                step_among(&mut Visualizer, 1, p, &others, tick);
            }
        };
        walk(&mut player, Direction::Right, 2);
        assert_eq!(player.0, 500.0);
        walk(&mut player, Direction::Up, 5);
        walk(&mut player, Direction::Right, 12);
        walk(&mut player, Direction::Down, 5);
        assert_eq!((player.0, player.1), (503.0, 400.0));
        player.0 = 501.25;
        walk(&mut player, Direction::Right, 1);
        assert_eq!(player.0, 501.5);
    }

    #[test]
    fn npc_stops_at_a_living_player_but_walks_through_a_dead_one() {
        let mut npc = (
            500.0,
            400.0,
            Player {
                hp: MAX_HP,
                direction: Direction::Right as i32,
                kind: Some(EntityKind::Npc(Npc {
                    home_x: 500.0,
                    home_y: 400.0,
                    ticks: 8,
                    ..Default::default()
                })),
                ..Default::default()
            },
        );
        for (hp, expected_x) in [(MAX_HP, 500.), (0, 500.1)] {
            let player = Player {
                hp,
                ..Default::default()
            };
            step_among(
                &mut Visualizer,
                1,
                &mut npc,
                &[(2, 501.0, 400.0, player)],
                1,
            );
            assert_eq!(npc.0, expected_x);
        }
    }

    fn step_pair(pair: &mut [(f32, f32, Player); 2], tick: u64) {
        let world = pair
            .iter()
            .enumerate()
            .map(|(id, &(x, y, ref p))| (id as u32, Entity::new(x, y, p.clone())))
            .collect();
        let view = View::new(&world, tick);
        for (id, (x, y, p)) in pair.iter_mut().enumerate() {
            Visualizer.step(id as u32, x, y, p, &view, &mut StepOutput::default());
        }
    }

    #[test]
    fn approaching_players_stop_apart_with_their_walking_directions() {
        let walker = |x, direction| {
            (
                x,
                400.,
                Player {
                    hp: MAX_HP,
                    direction: direction as i32,
                    ..Default::default()
                },
            )
        };
        let mut pair = [
            walker(500., Direction::Right),
            walker(503.25, Direction::Left),
        ];
        for tick in 1..=12 {
            step_pair(&mut pair, tick);
            assert!(pair[1].0 - pair[0].0 >= 1.);
        }
        assert_eq!(pair[1].0 - pair[0].0, 1.25);
        assert_eq!(pair[0].2.direction(), Direction::Right);
        assert_eq!(pair[1].2.direction(), Direction::Left);
    }

    #[test]
    fn diagonal_melee_chase_stays_clear_and_hits_the_player() {
        for offset in [4., 1.125] {
            let mut monster = (500., 400., monster(&mut Visualizer));
            let (x, y) = (500. + offset, 400. + offset);
            let player = Player {
                hp: MAX_HP,
                ..Default::default()
            };
            let others = [(7, x, y, player)];
            let mut hit = false;
            for tick in 1..=140 {
                let messages = step_among(&mut Visualizer, 3, &mut monster, &others, tick);
                assert!((x - monster.0).abs().max((y - monster.1).abs()) >= offset.min(1.25));
                if let [(7, message)] = messages.as_slice() {
                    assert_eq!(*message, damage(3, monster.2.facing()));
                    hit = true;
                    break;
                }
            }
            assert!(hit, "monster stalled at {:?}", (monster.0, monster.1));
        }
    }

    #[test]
    fn player_can_reach_and_hit_a_world_boss_without_entering_its_body() {
        let boss = spawned(|p| p.monster().is_some_and(|m| m.ground == 7))
            .pop()
            .unwrap()
            .2;
        let others = [(2, 503., 400., boss)];
        let mut player = (
            500.,
            400.,
            Player {
                hp: MAX_HP,
                direction: Direction::Right as i32,
                ..Default::default()
            },
        );
        for tick in 1..=16 {
            step_among(&mut Visualizer, 1, &mut player, &others, tick);
            assert!(503. - player.0 >= 1.5);
        }
        assert_eq!(player.0, 501.25);
        Visualizer.message(&mut player.2, attack(), true, 17);
        assert_eq!(
            step_among(&mut Visualizer, 1, &mut player, &others, 17),
            [(2, damage(1, Direction::Right))]
        );
    }

    #[test]
    fn coincident_players_walking_right_separate_smaller_id_first() {
        let walker = Player {
            hp: MAX_HP,
            direction: Direction::Right as i32,
            ..Default::default()
        };
        let mut pair = [(500., 400., walker.clone()), (500., 400., walker)];
        step_pair(&mut pair, 1);
        assert_eq!((pair[0].0, pair[1].0), (500.25, 500.));
        for tick in 2..=10 {
            step_pair(&mut pair, tick);
        }
        assert!(pair[0].0 - pair[1].0 >= 1.);
    }

    #[test]
    fn npcs_spawned_together_walk_apart() {
        let request = Player {
            kind: Some(EntityKind::Npc(Npc::default())),
            ..Default::default()
        };
        let npc = Visualizer.spawn(
            500.0,
            400.0,
            request.encode_to_vec().into(),
            true,
            String::new(),
        );
        let mut pair = [(500.0, 400.0, npc.clone()), (500.0, 400.0, npc)];
        for tick in 1..=1000 {
            step_pair(&mut pair, tick);
            if (pair[0].0 - pair[1].0).hypot(pair[0].1 - pair[1].1) >= 1.0 {
                return;
            }
        }
        panic!("NPCs never separated: {pair:?}");
    }

    #[test]
    fn approaching_npcs_stop_before_passing_each_other() {
        let npc = |x, direction| {
            (
                x,
                400.0,
                Player {
                    direction: direction as i32,
                    hp: MAX_HP,
                    kind: Some(EntityKind::Npc(Npc {
                        home_x: x,
                        home_y: 400.0,
                        ticks: 50,
                        ..Default::default()
                    })),
                    ..Default::default()
                },
            )
        };
        let mut pair = [npc(500.0, Direction::Right), npc(503.0, Direction::Left)];
        for tick in 1..=40 {
            step_pair(&mut pair, tick);
        }
        let gap = pair[1].0 - pair[0].0;
        assert!((1.0..1.21).contains(&gap), "gap {gap}");

        let mut pair = [npc(500.0, Direction::Right), npc(500.04, Direction::Left)];
        step_pair(&mut pair, 1);
        assert_eq!((pair[0].0, pair[1].0), (500.0, 500.04));
    }

    #[test]
    fn simultaneous_interrupts_push_in_the_lowest_attackers_direction() {
        let mut game = Visualizer;
        let target = (
            7,
            499.0,
            400.0,
            game.spawn(499.0, 400.0, Bytes::new(), true, String::new()),
        );
        let low = (2, Direction::Right);
        let high = (5, Direction::Left);
        for hits in [[low, high], [high, low]] {
            let mut prey = (500.0, 400.0, monster(&mut game));
            let Some(EntityKind::Monster(m)) = &mut prey.2.kind else {
                panic!("expected monster")
            };
            m.target = Some(7);
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 100);
            for (id, facing) in hits {
                game.message(&mut prey.2, damage(id, facing), false, 101);
            }
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 101);
            assert_eq!((prey.0, prey.1), (501.0, 400.0));
        }
    }

    #[test]
    fn simultaneous_knockbacks_leave_monsters_apart() {
        let knocked = |direction| {
            let mut m = monster(&mut Visualizer);
            m.attack_hit_at = Some(110);
            Visualizer.message(&mut m, damage(7, direction), false, 109);
            m
        };
        let mut pair = [
            (500., 400., knocked(Direction::Right)),
            (502.5, 400., knocked(Direction::Left)),
        ];
        step_pair(&mut pair, 109);
        assert!(pair[1].0 - pair[0].0 >= 1.);
    }

    #[test]
    fn boss_knockback_leaves_room_for_a_player_walking_into_its_landing() {
        for (player_x, boss_x) in [(502.625, 500.), (502.75, 501.)] {
            let mut boss = Player {
                hp: 100,
                attack_hit_at: Some(110),
                kind: Some(EntityKind::Monster(Monster {
                    species: MonsterSpecies::WorldBoss as i32,
                    ..Default::default()
                })),
                ..Default::default()
            };
            Visualizer.message(&mut boss, damage(7, Direction::Right), false, 109);
            let player = Player {
                hp: MAX_HP,
                direction: Direction::Left as i32,
                ..Default::default()
            };
            let mut pair = [(500., 400., boss), (player_x, 400., player)];
            step_pair(&mut pair, 109);
            assert_eq!((pair[0].0, pair[1].0), (boss_x, player_x - 0.25));
            assert_eq!(pair[0].2.attack_hit_at, None);
        }
    }

    #[test]
    fn a_wall_stops_knockback_but_does_not_restore_the_attack() {
        let mut game = Visualizer;
        let map = &*map::MAP;
        let (x, y) = (0..map.height)
            .flat_map(|y| (1..map.width).map(move |x| (x as f32, y as f32)))
            .find(|&(x, y)| !blocked(x, y) && blocked(x - 1.0, y))
            .unwrap();
        let mut prey = (x, y, monster(&mut game));
        let target = (
            7,
            x + 1.0,
            y,
            game.spawn(x + 1.0, y, Bytes::new(), true, String::new()),
        );
        game.message(&mut prey.2, damage(7, Direction::Left), false, 100);
        step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 100);
        game.message(&mut prey.2, damage(7, Direction::Left), false, 109);
        step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 109);
        assert_eq!((prey.0, prey.1), (x, y));
        assert_eq!(prey.2.attack_hit_at, None);
        assert!(step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 110).is_empty());
        assert!(prey.2.attack_hit_at.is_some_and(|hit| hit > 110));
    }

    #[test]
    fn lethal_damage_during_preparation_leaves_the_corpse_in_place() {
        let mut game = Visualizer;
        let mut prey = (500.0, 400.0, monster(&mut game));
        let target = (
            7,
            500.0,
            399.0,
            game.spawn(500.0, 399.0, Bytes::new(), true, String::new()),
        );
        game.message(&mut prey.2, damage(7, Direction::Up), false, 99);
        game.message(&mut prey.2, damage(7, Direction::Up), false, 100);
        step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 100);
        assert_eq!(prey.2.attack_hit_at, Some(110));
        game.message(&mut prey.2, damage(7, Direction::Up), false, 109);
        assert_eq!(
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 109),
            [(7, kill())]
        );
        assert_eq!((prey.0, prey.1), (500.0, 400.0));
    }

    #[test]
    fn player_and_npc_interrupt_a_monster_then_it_closes_the_gap_again() {
        let mut game = Visualizer;
        let edge = ground_bounds(0).2;
        for npc in [None, Some(Npc::default())] {
            let request = Player {
                kind: npc.map(EntityKind::Npc),
                ..Default::default()
            };
            let mut attacker = (
                edge - 1.0,
                400.0,
                game.spawn(
                    edge - 1.0,
                    400.0,
                    request.encode_to_vec().into(),
                    true,
                    String::new(),
                ),
            );
            let mut prey = (edge, 400.0, monster(&mut game));
            game.message(&mut prey.2, damage(7, Direction::Right), false, 100);
            let target = (7, attacker.0, attacker.1, attacker.2.clone());
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 100);
            assert_eq!((prey.0, prey.1), (edge, 400.0));
            assert_eq!(prey.2.attack_hit_at, Some(110));
            if npc.is_none() {
                walk(&mut game, &mut attacker.2, Direction::Right);
                walk(&mut game, &mut attacker.2, Direction::None);
                game.message(&mut attacker.2, attack(), true, 108);
            }
            let sent = step_among(
                &mut game,
                7,
                &mut attacker,
                &[(3, prey.0, prey.1, prey.2.clone())],
                108,
            );
            let [(3, hit)] = sent.as_slice() else {
                panic!("expected a hit: {sent:?}")
            };
            game.message(&mut prey.2, hit.clone(), false, 109);
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 109);
            assert_eq!((prey.0, prey.1), (edge + 1.0, 400.0));
            assert_eq!(prey.2.attack_hit_at, None);
            for tick in 110..150 {
                assert!(
                    step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), tick)
                        .is_empty()
                );
                if prey.2.attack_hit_at.is_some() {
                    break;
                }
            }
            let separation = if npc.is_none() { 1.25 } else { 1.1 };
            assert!((separation..separation + 0.0751).contains(&(prey.0 - target.1)));
            assert!(prey.2.attack_hit_at.is_some_and(|hit| hit > 110));
        }
    }

    #[test]
    fn monster_attacks_when_the_final_stride_rounds_to_its_current_position() {
        let mut game = Visualizer;
        let mut monster = (513.0, 400.0, monster(&mut game));
        let player = game.spawn(511.99997, 400.0, Bytes::new(), true, String::new());
        let target = (7, 511.99997, 400.0, player);
        game.message(&mut monster.2, damage(7, Direction::Right), false, 100);
        for tick in 100..110 {
            assert!(
                step_among(
                    &mut game,
                    3,
                    &mut monster,
                    std::slice::from_ref(&target),
                    tick
                )
                .is_empty()
            );
            assert_eq!((monster.0, monster.1), (513.0, 400.0));
        }
        assert_eq!(
            step_among(
                &mut game,
                3,
                &mut monster,
                std::slice::from_ref(&target),
                110
            ),
            vec![(7, damage(3, Direction::Left))]
        );
        assert_eq!((monster.0, monster.1), (513.0, 400.0));
        assert_eq!(monster.2.direction(), Direction::None);
    }

    #[test]
    fn an_idle_monster_hunts_the_nearest_living_player_in_range() {
        let mut game = Visualizer;
        let mut hunter = (500.0, 400.0, monster(&mut game));
        let player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        let npc = Player {
            kind: Some(EntityKind::Npc(Npc::default())),
            ..player.clone()
        };
        let mut others = vec![
            (1, 507.0, 400.0, player.clone()),
            (2, 498.5, 400.0, npc),
            (4, 501.0, 400.0, Player::default()),
            (5, 500.0, 401.0, monster(&mut game)),
        ];
        step_among(&mut game, 3, &mut hunter, &others, 0);
        assert_eq!(hunter.2.monster().unwrap().target, None);

        let (x, y) = (hunter.0, hunter.1);
        others.extend([
            (9, x - 4.0, y, player.clone()),
            (6, x, y + 5.0, player.clone()),
            (7, x + 4.0, y, player),
        ]);
        let hit = (1..120).find_map(|tick| {
            step_among(&mut game, 3, &mut hunter, &others, tick)
                .into_iter()
                .next()
        });
        assert_eq!(hit, Some((7, damage(3, Direction::Right))));
        assert!(hunter.0 > x);
    }

    #[test]
    fn a_hit_monster_walks_to_its_attacker_and_attacks_it() {
        let mut game = Visualizer;
        let player = (
            7,
            504.0,
            400.0,
            game.spawn(504.0, 400.0, Bytes::new(), true, String::new()),
        );
        let mut monster = (500.0, 400.0, monster(&mut game));
        game.message(&mut monster.2, damage(7, Direction::Left), false, 100);

        let mut hits = Vec::new();
        for tick in 100..200 {
            let out = step_among(
                &mut game,
                3,
                &mut monster,
                std::slice::from_ref(&player),
                tick,
            );
            if !out.is_empty() {
                assert_eq!(out, vec![(7, damage(3, Direction::Right))], "tick {tick}");
                assert!(
                    (1.25..1.326).contains(&(player.1 - monster.0)),
                    "tick {tick}"
                );
                assert_eq!(monster.1, player.2);
                hits.push(tick);
            }
        }
        assert!(hits.len() >= 2, "{hits:?}");
        assert!(
            hits.windows(2)
                .all(|w| w[1] - w[0] == MonsterSpecies::Melee.spec().prepare_ticks + ATTACK_TICKS),
            "{hits:?}"
        );
        assert_eq!(monster.2.facing(), Direction::Right);
    }

    #[test]
    fn a_monster_waits_for_its_attack_to_end_before_following_a_fleeing_target() {
        let mut game = Visualizer;
        let mut monster = (500.0, 400.0, monster(&mut game));
        let player = game.spawn(500.5, 400.0, Bytes::new(), true, String::new());
        game.message(&mut monster.2, damage(7, Direction::Left), false, 100);
        let nearby = (7, 500.5, 400.0, player.clone());
        assert!(step_among(&mut game, 3, &mut monster, &[nearby], 100).is_empty());
        assert_eq!((monster.0, monster.1), (500.0, 400.0));
        let fled = (7, 504.0, 400.0, player);
        let end = monster.2.attack_hit_at.unwrap() + ATTACK_TICKS;
        for tick in 101..end {
            assert!(
                step_among(
                    &mut game,
                    3,
                    &mut monster,
                    std::slice::from_ref(&fled),
                    tick
                )
                .is_empty()
            );
            assert_eq!((monster.0, monster.1), (500.0, 400.0), "tick {tick}");
        }
        assert!(
            step_among(&mut game, 3, &mut monster, std::slice::from_ref(&fled), end).is_empty()
        );
        assert!(monster.0 > 500.0);
    }

    #[test]
    fn monster_hits_only_a_living_target_strictly_in_front() {
        let mut game = Visualizer;
        let alive = game.spawn(501.0, 400.0, Bytes::new(), true, String::new());
        let dead = Player {
            hp: 0,
            ..alive.clone()
        };
        for (x, y, state) in [
            (501.0, 400.0, dead),
            (499.0, 400.0, alive.clone()),
            (500.0, 401.0, alive.clone()),
        ] {
            let mut monster = (500.0, 400.0, monster(&mut game));
            game.message(&mut monster.2, damage(7, Direction::Left), false, 100);
            step_among(
                &mut game,
                3,
                &mut monster,
                &[(7, 501.0, 400.0, alive.clone())],
                100,
            );
            assert!(step_among(&mut game, 3, &mut monster, &[(7, x, y, state)], 110).is_empty());
        }
    }

    /// 쫓기를 그만두고 돌아다니는 몬스터는 걷는 쪽을 본다. 쫓던 쪽을 계속 보면 클라이언트에서 한쪽을 보며 다른 쪽으로 걷는다.
    #[test]
    fn a_monster_roaming_after_a_chase_faces_where_it_walks() {
        let mut game = Visualizer;
        let mut monster = spawned(|p| p.is_monster()).remove(0);
        game.message(&mut monster.2, damage(7, Direction::Right), false, 100);
        let player = (
            7,
            monster.0 + 1.0,
            monster.1,
            game.spawn(0.0, 0.0, Bytes::new(), true, String::new()),
        );
        step_among(
            &mut game,
            3,
            &mut monster,
            std::slice::from_ref(&player),
            100,
        );
        let chased = monster.2.facing();

        let mut walked = Vec::new();
        for tick in 101..1000 {
            step_among(&mut game, 3, &mut monster, &[], tick);
            if monster.2.direction() != Direction::None {
                assert_eq!(monster.2.facing(), monster.2.direction(), "tick {tick}");
                walked.push(monster.2.direction());
            }
        }
        assert!(walked.iter().any(|&d| d != chased), "{walked:?}");
    }

    /// 때린 대상을 사냥터 밖까지 쫓다가, 대상이 죽거나 멀어지면 걸어서 돌아온다.
    #[test]
    fn a_chasing_monster_walks_outside_and_returns_when_its_target_is_lost() {
        let mut game = Visualizer;
        let edge = ground_bounds(0).2;
        let mut monster = (edge, 400.0, monster(&mut game));
        game.message(&mut monster.2, damage(7, Direction::Left), false, 100);
        let player = game.spawn(edge + 4.0, 400.0, Bytes::new(), true, String::new());
        let target = (7, edge + 4.0, 400.0, player.clone());
        for tick in 100..120 {
            step_among(
                &mut game,
                3,
                &mut monster,
                std::slice::from_ref(&target),
                tick,
            );
        }
        assert!(monster.0 > edge + 0.5);
        let dead = Player {
            hp: 0,
            ..player.clone()
        };
        for lost in [(7, edge + 20.0, 400.0, player), (7, target.1, 400.0, dead)] {
            let mut returning = monster.clone();
            step_among(
                &mut game,
                3,
                &mut returning,
                std::slice::from_ref(&lost),
                120,
            );
            assert_eq!(returning.2.monster().unwrap().target, None);
            assert!(edge < returning.0 && returning.0 < monster.0);
            for tick in 121..160 {
                step_among(
                    &mut game,
                    3,
                    &mut returning,
                    std::slice::from_ref(&lost),
                    tick,
                );
            }
            assert!(returning.0 <= edge);
        }
    }

    /// 플레이어는 피해로 HP를 잃고 0이면 죽는다. 죽은 동안 입력이 있어도 움직이지 않고, Space를 눌러도 공격하지 않으며,
    /// RESPAWN_TICKS 뒤에 시작 마을에서 HP가 찬 채로 되살아나 다시 걷는다.
    #[test]
    fn a_dead_player_stays_still_then_respawns_full_in_the_start_village() {
        let mut game = Visualizer;
        let mut player = (
            520.0,
            400.0,
            game.spawn(520.0, 400.0, Bytes::new(), true, String::new()),
        );
        player.2.hp = DAMAGE;
        game.message(&mut player.2, damage(3, Direction::Right), false, 100);
        assert_eq!(player.2.hp, 0);
        let right = PlayerInput {
            direction: Direction::Right as i32,
        };
        game.input(&mut player.2, right.encode_to_vec().into());
        game.message(&mut player.2, attack(), true, 101);
        let monster = (3, 521.0, 400.0, monster(&mut game));
        for tick in 101..100 + RESPAWN_TICKS {
            let out = step_among(
                &mut game,
                7,
                &mut player,
                std::slice::from_ref(&monster),
                tick,
            );
            assert_eq!(out, vec![], "tick {tick}");
            assert_eq!((player.0, player.1), (520.0, 400.0), "tick {tick}");
        }

        step_among(
            &mut game,
            7,
            &mut player,
            std::slice::from_ref(&monster),
            100 + RESPAWN_TICKS,
        );
        let (x, y) = (player.0, player.1);
        assert!((x - START.0 as f32).abs() <= 18. && (y - START.1 as f32).abs() <= 18.);
        assert_eq!(player.2.hp, MAX_HP);
        step_among(&mut game, 7, &mut player, &[], 101 + RESPAWN_TICKS);
        assert!(player.0 > x);
    }

    #[test]
    fn respawning_home_and_patrol_npcs_and_monsters_clear_an_occupied_destination() {
        let home = Npc {
            home_x: 520.,
            home_y: 400.,
            seed: 3,
            ..Default::default()
        };
        let patrol = Npc {
            patrol: Some(map::nearest_patrol(520., 400.)),
            ..Default::default()
        };
        for kind in [
            EntityKind::Npc(home),
            EntityKind::Npc(patrol),
            EntityKind::Monster(Monster {
                species: MonsterSpecies::WorldBoss as i32,
                ground: 7,
                seed: 7,
                ..Default::default()
            }),
        ] {
            let mut dead = (
                520.,
                400.,
                Player {
                    kind: Some(kind),
                    ..Default::default()
                },
            );
            let mut destination = dead.clone();
            step(&mut Visualizer, &mut destination, 100);
            let standing = [(
                42,
                destination.0,
                destination.1,
                Player {
                    hp: MAX_HP,
                    ..Default::default()
                },
            )];
            for tick in 100..=102 {
                step_among(&mut Visualizer, 7, &mut dead, &standing, tick);
            }
            let distance = (dead.0 - destination.0)
                .abs()
                .max((dead.1 - destination.1).abs());
            assert!(distance >= if dead.2.is_monster() { 1.5 } else { 1. });
            assert!(!dead.2.placing);
        }
    }

    #[test]
    fn monster_reviving_at_an_occupied_corner_settles_inside_its_ground() {
        let (x, y, xmax, ymax) = ground_bounds(0);
        let mut monster = (
            x,
            y,
            Player {
                kind: Some(EntityKind::Monster(Monster::default())),
                ..Default::default()
            },
        );
        let others = [(
            7,
            x,
            y,
            Player {
                hp: MAX_HP,
                ..Default::default()
            },
        )];
        for tick in 1..=2 {
            step_among(&mut Visualizer, 0, &mut monster, &others, tick);
        }
        assert!((x..=xmax).contains(&monster.0) && (y..=ymax).contains(&monster.1));
        assert!((monster.0 - x).max(monster.1 - y) >= 1.);
        assert!(!monster.2.placing);
    }

    #[test]
    fn reviving_in_place_leaves_room_for_an_approaching_player() {
        let mut destination = (520., 400., Player::default());
        step_among(&mut Visualizer, 0, &mut destination, &[], 1);
        let (x, y) = (destination.0, destination.1);
        let walker = Player {
            hp: MAX_HP,
            direction: Direction::Left as i32,
            ..Default::default()
        };
        let mut pair = [(x, y, Player::default()), (x + 1.125, y, walker)];
        step_pair(&mut pair, 1);
        assert!((pair[0].0 - pair[1].0).abs().max((pair[0].1 - y).abs()) >= 1.);
    }

    #[test]
    fn players_killed_on_the_same_tick_respawn_at_different_positions() {
        let mut pair = [520., 521.].map(|x| {
            (
                x,
                400.,
                Player {
                    hp: DAMAGE,
                    ..Default::default()
                },
            )
        });
        for (_, _, player) in &mut pair {
            Visualizer.message(player, damage(3, Direction::Right), false, 100);
        }
        step_pair(&mut pair, 100 + RESPAWN_TICKS);
        let [first, second] = pair.map(|(x, y, player)| {
            assert_eq!(player.hp, MAX_HP);
            (x, y)
        });
        assert_ne!(first, second);
    }

    #[test]
    fn respawning_players_land_on_open_tiles_inside_the_start_village() {
        for tick in 100..164 {
            let mut dead = (520., 400., Player::default());
            step_among(&mut Visualizer, 7, &mut dead, &[], tick);
            let (x, y, _) = dead;
            assert!((x - START.0 as f32).abs() <= 18. && (y - START.1 as f32).abs() <= 18.);
            assert!(!blocked(x, y), "tick {tick}: ({x}, {y})");
        }
    }

    #[test]
    fn client_and_file_spawns_place_npcs_and_monsters_off_standing_characters() {
        let standing = [(
            42,
            520.,
            400.,
            Player {
                hp: MAX_HP,
                ..Default::default()
            },
        )];
        let boss = Player {
            kind: Some(EntityKind::Monster(Monster {
                species: MonsterSpecies::WorldBoss as i32,
                ..Default::default()
            })),
            ..Default::default()
        };
        for (content, client, separation) in [
            (npc_request(), true, 1.),
            (npc_request(), false, 1.),
            (boss.encode_to_vec().into(), false, 1.5),
        ] {
            let mut new = (
                520.,
                400.,
                Visualizer.spawn(520., 400., content, client, String::new()),
            );
            step_among(&mut Visualizer, 7, &mut new, &standing, 100);
            assert!((new.0 - 520.).abs().max((new.1 - 400.).abs()) >= separation);
        }
    }

    /// 클라이언트가 spawn한 플레이어는 다른 entity와 겹치면 빈 자리로 옮기고, 서 있는 자리가 빈 것을 본 step에서 놓기를 마친다.
    #[test]
    fn a_spawned_player_moves_off_an_occupied_spot_and_settles_where_it_is_free() {
        let mut game = Visualizer;
        let npc = (
            1,
            520.0,
            400.0,
            Player {
                hp: MAX_HP,
                kind: Some(EntityKind::Npc(Npc::default())),
                ..Default::default()
            },
        );
        let spawn = |game: &mut Visualizer| {
            (
                520.0,
                400.0,
                game.spawn(520.0, 400.0, Bytes::new(), true, String::new()),
            )
        };
        let mut player = spawn(&mut game);
        step_among(&mut game, 7, &mut player, std::slice::from_ref(&npc), 100);
        let moved = (player.0, player.1);
        assert!((moved.0 - 520.0).abs().max((moved.1 - 400.0).abs()) >= 1.);
        assert!(player.2.placing);
        step_among(&mut game, 7, &mut player, std::slice::from_ref(&npc), 101);
        assert_eq!((player.0, player.1), moved);
        assert!(!player.2.placing);

        let mut alone = spawn(&mut game);
        step_among(&mut game, 7, &mut alone, &[], 100);
        assert_eq!((alone.0, alone.1), (520.0, 400.0));
        assert!(!alone.2.placing);
    }

    /// 같은 tick에 한 자리에 놓인 두 플레이어는 id가 작은 쪽이 서고 큰 쪽이 옮긴다.
    #[test]
    fn of_two_players_placed_on_one_spot_the_smaller_id_stays() {
        let mut game = Visualizer;
        let state = game.spawn(520.0, 400.0, Bytes::new(), true, String::new());
        let [mut small, mut large] = [(); 2].map(|_| (520.0, 400.0, state.clone()));
        step_among(
            &mut game,
            7,
            &mut small,
            &[(8, 520.0, 400.0, state.clone())],
            100,
        );
        step_among(&mut game, 8, &mut large, &[(7, 520.0, 400.0, state)], 100);
        assert_eq!((small.0, small.1, small.2.placing), (520.0, 400.0, false));
        assert!((large.0 - 520.0).abs().max((large.1 - 400.0).abs()) >= 1.);
    }

    /// 쫓던 플레이어가 죽거나 월드 뷰에서 보이지 않으면 치지 않고 쫓기를 그만둔다.
    #[test]
    fn a_monster_gives_up_on_a_dead_or_unseen_target() {
        let mut game = Visualizer;
        let mut dead = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        dead.hp = 0;
        for others in [vec![(7, 501.0, 400.0, dead)], vec![]] {
            let mut monster = (500.0, 400.0, monster(&mut game));
            game.message(&mut monster.2, damage(7, Direction::Left), false, 100);
            assert_eq!(step_among(&mut game, 3, &mut monster, &others, 100), vec![]);
            assert_eq!(monster.2.monster().unwrap().target, None, "{others:?}");
        }
    }
}
