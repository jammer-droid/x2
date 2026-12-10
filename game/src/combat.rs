use prost::Message;
use prost::bytes::Bytes;
use x2::world::{StepOutput, View, WORLD_MAX};

use crate::map::{START, VILLAGE, blocked, ground_bounds};
use crate::movement::{BODY_SIZE, BOSS_BODY_SIZE, PLACE_RANGE, WORLD, free_at, place, toward};
use crate::proto::message_content::Kind;
use crate::proto::player::Kind as EntityKind;
use crate::proto::{
    Damage, Direction, Kill, MessageContent, MonsterAttack, MonsterSpec, MonsterSpecies, Player,
};
use crate::visualizer::{MAX_HP, NPC_ROAM, xorshift};

/// 플레이어와 NPC의 공격이 닿는 반경. 월드 뷰를 읽는 반경이라 halo의 폭보다 좁다(docs/adr/0022).
pub(crate) const REACH: f32 = 2.0;
pub(crate) const KNOCKBACK_DISTANCE: f32 = 1.0;
/// 몬스터 한 마리를 잡은 플레이어가 얻는 경험치
pub(crate) const KILL_EXP: u32 = 10;

/// 공격 한 번의 피해
pub(crate) const DAMAGE: u32 = 10;
/// 맞은 플레이어가 다시 피해를 받기까지의 tick 수
const INVULNERABLE_TICKS: u64 = 20;
/// 죽은 뒤 되살아날 수 있을 때까지의 최소 tick 수
pub(crate) const RESPAWN_TICKS: u64 = 60;
/// 공격이 이어지는 tick 수. 맵 파일에 실어 클라이언트도 이 동안 그린다.
pub(crate) const ATTACK_TICKS: u64 = 8;

impl MonsterSpecies {
    pub(crate) const fn spec(self) -> MonsterSpec {
        const MELEE: MonsterSpec = MonsterSpec {
            attack: MonsterAttack::Melee as i32,
            radius: 1.5,
            prepare_ticks: 10,
            damage: DAMAGE,
            max_hp: MAX_HP,
            respawn_ticks: RESPAWN_TICKS,
            body_size: BODY_SIZE,
        };
        match self {
            Self::Melee => MELEE,
            Self::Ranged => MonsterSpec {
                attack: MonsterAttack::Ranged as i32,
                radius: 5.,
                ..MELEE
            },
            Self::Area => MonsterSpec {
                attack: MonsterAttack::Area as i32,
                radius: 2.5,
                prepare_ticks: 20,
                ..MELEE
            },
            Self::WorldBoss => MonsterSpec {
                attack: MonsterAttack::Area as i32,
                radius: 4.,
                prepare_ticks: 20,
                damage: 10,
                max_hp: 300,
                respawn_ticks: 600,
                body_size: BOSS_BODY_SIZE,
            },
        }
    }
}

impl Player {
    pub(crate) fn max_hp(&self) -> u32 {
        self.monster().map_or(MAX_HP, |m| m.species().spec().max_hp)
    }

    fn respawn_ticks(&self) -> u64 {
        self.monster()
            .map_or(RESPAWN_TICKS, |m| m.species().spec().respawn_ticks)
    }
}

/// 몬스터가 공격 준비를 마치고 반격할 수 있도록 NPC는 다음 공격까지 더 오래 기다린다.
const NPC_ATTACK_INTERVAL: u64 = 20;

#[derive(Debug, PartialEq, Eq)]
enum AttackPhase {
    Idle,
    Preparing,
    Hit,
    Recovering,
}

fn attack_phase(player: &Player, tick: u64) -> AttackPhase {
    let repeat_after = if player.is_npc() {
        NPC_ATTACK_INTERVAL
    } else {
        ATTACK_TICKS
    };
    match player.attack_hit_at {
        Some(hit) if tick < hit => AttackPhase::Preparing,
        Some(hit) if tick == hit => AttackPhase::Hit,
        Some(hit) if tick - hit < repeat_after => AttackPhase::Recovering,
        _ => AttackPhase::Idle,
    }
}

pub(crate) enum Attack<'a> {
    Requested,
    Npc {
        id: u32,
        target: u32,
        direction: Direction,
        out: &'a mut Vec<(u32, Bytes)>,
    },
    Monster,
}

pub(crate) fn start(player: &mut Player, tick: u64, attack: Attack<'_>) {
    let prepare = match attack {
        Attack::Requested => {
            if player.hp == 0 || attack_phase(player, tick) != AttackPhase::Idle {
                return;
            }
            0
        }
        Attack::Npc {
            id,
            target,
            direction,
            out,
        } => {
            player.direction = Direction::None as i32;
            player.facing = direction as i32;
            out.push((target, damage(id, direction, DAMAGE)));
            0
        }
        Attack::Monster => player.monster().unwrap().species().spec().prepare_ticks,
    };
    start_attack(player, tick, prepare);
}

fn start_attack(player: &mut Player, tick: u64, prepare_ticks: u64) {
    player.attack_hit_at = Some(tick + prepare_ticks);
    if let Some(EntityKind::Monster(monster)) = &mut player.kind {
        monster.attack_target = monster.target;
    }
}

pub(crate) fn receive(player: &mut Player, kind: Kind, tick: u64) {
    match kind {
        Kind::Damage(damage) => apply_damage(player, damage, tick),
        Kind::Kill(Kill { exp }) => player.exp += exp,
        Kind::Heal(_) if player.is_player() && player.hp > 0 => {
            player.pending_heal = (player.pending_heal + 10).min(MAX_HP);
        }
        _ => {}
    }
}

fn apply_damage(player: &mut Player, damage: Damage, tick: u64) {
    if player.hp == 0 || tick < player.invulnerable_until {
        return;
    }
    player.hp = player.hp.saturating_sub(damage.amount);
    let preparing = attack_phase(player, tick) == AttackPhase::Preparing;
    if let Some(EntityKind::Monster(monster)) = &mut player.kind {
        // 같은 tick의 취소는 메시지 순서가 아니라 공격자 id로 밀릴 쪽을 정한다.
        let pending = monster.knockback() != Direction::None;
        if player.hp == 0 || !pending || Some(damage.from) < monster.target {
            monster.target = Some(damage.from);
            if preparing || pending {
                player.attack_hit_at = None;
                monster.attack_target = None;
                monster.knockback = damage.facing;
            }
        }
        if player.hp == 0 {
            player.placing = false;
            monster.knockback = Direction::None as i32;
        }
    } else if !player.is_npc() {
        player.invulnerable_until = tick + INVULNERABLE_TICKS;
    }
    if player.hp == 0 {
        player.respawn_at = tick + player.respawn_ticks();
    }
}

fn died_this_tick(player: &Player, tick: u64) -> bool {
    player.hp == 0 && player.respawn_at == tick + player.respawn_ticks()
}

fn respawn_if_due(player: &mut Player, tick: u64) -> bool {
    if tick < player.respawn_at || (player.is_monster() && player.placing) {
        return false;
    }
    player.placing = true;
    if let Some(EntityKind::Monster(monster)) = &mut player.kind {
        monster.target = None;
    } else {
        player.hp = player.max_hp();
    }
    true
}

pub(crate) fn settle(id: u32, x: &mut f32, y: &mut f32, player: &mut Player, view: &View<Player>) {
    let start = (*x, *y);
    let bounds = player.monster().map_or(WORLD, |m| ground_bounds(m.ground));
    if let Some(at) = place(id, start, player, bounds, view) {
        (*x, *y) = at;
        player.placing = at != start;
        if !player.placing && player.hp == 0 {
            player.hp = player.max_hp();
        }
    } else {
        // 죽은 몬스터는 다음 tick에 사냥터 안의 다른 자리에서 다시 놓는다.
        player.placing = false;
    }
}

/// 죽음·넉백·공격 순으로 처리한다. 이번 tick에 행동과 걸음을 건너뛰면 true.
pub(crate) fn step(
    id: u32,
    x: &mut f32,
    y: &mut f32,
    player: &mut Player,
    view: &View<Player>,
    out: &mut StepOutput,
) -> bool {
    let tick = view.tick();
    let heal = std::mem::take(&mut player.pending_heal);
    if heal != 0 && player.hp > 0 {
        player.hp = (player.hp + heal).min(MAX_HP);
    }
    if player.hp == 0 {
        if died_this_tick(player, tick)
            && let Some(target) = player.monster().and_then(|m| m.target)
        {
            out.messages.push((target, kill()));
            out.spawns.push((*x, *y, crate::pickup::drop_content()));
        }
        if respawn_if_due(player, tick) {
            if let Some(EntityKind::Monster(monster)) = &mut player.kind {
                let (x0, y0, x1, y1) = ground_bounds(monster.ground);
                xorshift(&mut monster.seed);
                *x = x0 + (monster.seed % 1001) as f32 / 1000.0 * (x1 - x0);
                xorshift(&mut monster.seed);
                *y = y0 + (monster.seed % 1001) as f32 / 1000.0 * (y1 - y0);
            } else if let Some(EntityKind::Npc(npc)) = &mut player.kind {
                if npc.patrol.is_some() {
                    return true; // 집 대신 쓰러진 경로에서 순회를 이어 간다.
                }
                const SIDE: u32 = 2 * NPC_ROAM as u32 + 1;
                xorshift(&mut npc.seed);
                let start = npc.seed % (SIDE * SIDE);
                for offset in 0..SIDE * SIDE {
                    let cell = (start + offset) % (SIDE * SIDE);
                    let nx = (npc.home_x + ((cell % SIDE) as f32 - NPC_ROAM)).clamp(0.0, WORLD_MAX);
                    let ny = (npc.home_y + ((cell / SIDE) as f32 - NPC_ROAM)).clamp(0.0, WORLD_MAX);
                    if (nx, ny) != (*x, *y) && !blocked(nx, ny) {
                        (*x, *y) = (nx, ny);
                        break;
                    }
                }
            } else {
                const RADIUS: i32 = VILLAGE - PLACE_RANGE as i32;
                const SIDE: u32 = (2 * RADIUS + 1) as u32;
                let mut seed = id ^ tick as u32;
                xorshift(&mut seed);
                let start = seed % (SIDE * SIDE);
                for offset in 0..SIDE * SIDE {
                    let cell = (start + offset) % (SIDE * SIDE);
                    let nx = (START.0 - RADIUS + (cell % SIDE) as i32) as f32;
                    let ny = (START.1 - RADIUS + (cell / SIDE) as i32) as f32;
                    if !blocked(nx, ny) {
                        (*x, *y) = (nx, ny);
                        break;
                    }
                }
            }
        }
        return true;
    }

    let phase = attack_phase(player, tick);
    let facing = player.facing();
    if let Some(EntityKind::Monster(monster)) = &mut player.kind {
        let direction = monster.knockback();
        if direction != Direction::None {
            monster.knockback = Direction::None as i32;
            let (dx, dy) = toward(direction);
            let to = (
                (*x + dx * KNOCKBACK_DISTANCE).clamp(0., WORLD_MAX),
                (*y + dy * KNOCKBACK_DISTANCE).clamp(0., WORLD_MAX),
            );
            if free_at(
                to,
                monster.species().spec().body_size,
                KNOCKBACK_DISTANCE,
                view,
                |other, p| {
                    if other == id {
                        None
                    } else {
                        crate::movement::body(p)
                    }
                },
            ) {
                (*x, *y) = to;
            }
            return true;
        }
        if phase == AttackPhase::Hit
            && let Some(target) = monster.attack_target.take()
        {
            let spec = monster.species().spec();
            let attack = spec.attack();
            let (fx, fy) = toward(facing);
            let mut hit = None;
            for (other, tx, ty, p) in view.near(*x, *y, spec.radius) {
                if p.hp == 0 {
                    continue;
                }
                let hits = match attack {
                    MonsterAttack::Area => p.is_player(),
                    MonsterAttack::Ranged if other == target => {
                        let content = crate::projectile::launch(id, facing, tx - *x, ty - *y);
                        out.spawns.push((*x, *y, content));
                        break;
                    }
                    MonsterAttack::Ranged => false,
                    MonsterAttack::Melee => other == target && (tx - *x) * fx + (ty - *y) * fy > 0.,
                };
                if hits {
                    out.messages.push((
                        other,
                        hit.get_or_insert_with(|| damage(id, facing, spec.damage))
                            .clone(),
                    ));
                    if attack != MonsterAttack::Area {
                        break;
                    }
                }
            }
        }
    } else if phase == AttackPhase::Hit {
        let (fx, fy) = toward(facing);
        let mut hit = None;
        for (target, tx, ty, other) in view.near(*x, *y, REACH) {
            if other.is_monster() && other.hp > 0 && (tx - *x) * fx + (ty - *y) * fy > 0.0 {
                out.messages.push((
                    target,
                    hit.get_or_insert_with(|| damage(id, facing, DAMAGE))
                        .clone(),
                ));
            }
        }
    }
    if phase != AttackPhase::Idle && (player.is_monster() || player.is_npc()) {
        player.direction = Direction::None as i32;
        return true;
    }
    false
}

pub(crate) fn damage(id: u32, facing: Direction, amount: u32) -> Bytes {
    MessageContent {
        kind: Some(Kind::Damage(Damage {
            from: id,
            facing: facing as i32,
            amount,
        })),
    }
    .encode_to_vec()
    .into()
}

pub(crate) fn kill() -> Bytes {
    MessageContent {
        kind: Some(Kind::Kill(Kill { exp: KILL_EXP })),
    }
    .encode_to_vec()
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Monster;

    fn hit(from: u32) -> Damage {
        Damage {
            from,
            facing: Direction::Right as i32,
            amount: DAMAGE,
        }
    }

    #[test]
    fn only_the_contact_tick_hits_with_or_without_preparation() {
        use AttackPhase::*;
        let mut player = Player::default();
        assert_eq!(attack_phase(&player, 0), Idle);
        start_attack(&mut player, 0, 0);
        assert_eq!(attack_phase(&player, 0), Hit);
        start_attack(&mut player, 100, 10);
        assert_eq!(attack_phase(&player, 100), Preparing);
        assert_eq!(attack_phase(&player, 109), Preparing);
        assert_eq!(attack_phase(&player, 110), Hit);
        assert_eq!(attack_phase(&player, 111), Recovering);
        assert_eq!(attack_phase(&player, 118), Idle);
    }

    #[test]
    fn damage_cancels_only_before_contact() {
        use AttackPhase::*;
        for (tick, expected) in [(109, Idle), (110, Hit), (111, Recovering)] {
            let mut monster = Player {
                hp: MAX_HP,
                kind: Some(EntityKind::Monster(Monster::default())),
                ..Default::default()
            };
            start_attack(&mut monster, 100, 10);
            apply_damage(&mut monster, hit(7), tick);
            assert_eq!(attack_phase(&monster, tick), expected, "tick {tick}");
        }
    }

    #[test]
    fn player_can_take_damage_again_on_the_first_unprotected_tick() {
        let mut player = Player {
            hp: 30,
            ..Player::default()
        };
        apply_damage(&mut player, hit(1), 100);
        apply_damage(&mut player, hit(1), 119);
        assert_eq!(player.hp, 20);
        apply_damage(&mut player, hit(1), 120);
        assert_eq!(player.hp, 10);
    }

    #[test]
    fn lethal_hit_marks_only_its_tick_and_keeps_the_killer() {
        let mut monster = Player {
            hp: 3,
            kind: Some(EntityKind::Monster(Monster::default())),
            ..Player::default()
        };
        apply_damage(&mut monster, hit(4), 100);
        apply_damage(&mut monster, hit(5), 101);

        assert_eq!(monster.hp, 0);
        assert!(died_this_tick(&monster, 100));
        assert!(!died_this_tick(&monster, 101));
        assert_eq!(monster.monster().unwrap().target, Some(4));
    }
}
