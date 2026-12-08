use crate::proto::{Damage, Direction, Player};
use crate::visualizer::MAX_HP;

/// 공격 한 번의 피해
pub(crate) const DAMAGE: u32 = 10;
/// 맞은 플레이어가 다시 피해를 받기까지의 tick 수
const INVULNERABLE_TICKS: u64 = 20;
/// 죽은 뒤 되살아날 때까지의 tick 수
pub(crate) const RESPAWN_TICKS: u64 = 60;
/// 공격이 이어지는 tick 수. 맵 파일에 실어 클라이언트도 이 동안 그린다.
pub(crate) const ATTACK_TICKS: u64 = 8;

pub(crate) const MONSTER_PREPARE_TICKS: u64 = 10;
/// 몬스터가 공격 준비를 마치고 반격할 수 있도록 NPC는 다음 공격까지 더 오래 기다린다.
const NPC_ATTACK_INTERVAL: u64 = 20;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AttackPhase {
    Idle,
    Preparing,
    Hit,
    Recovering,
}

pub(crate) fn attack_phase(player: &Player, tick: u64) -> AttackPhase {
    let repeat_after = if player.npc.is_some() {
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

pub(crate) fn start_attack(player: &mut Player, tick: u64, prepare_ticks: u64) {
    player.attack_hit_at = Some(tick + prepare_ticks);
    if let Some(monster) = &mut player.monster {
        monster.attack_target = monster.target;
    }
}

pub(crate) fn apply_damage(player: &mut Player, damage: Damage, tick: u64) {
    if player.hp == 0 || tick < player.invulnerable_until {
        return;
    }
    player.hp = player.hp.saturating_sub(DAMAGE);
    let preparing = attack_phase(player, tick) == AttackPhase::Preparing;
    if let Some(monster) = &mut player.monster {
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
            monster.knockback = Direction::None as i32;
        }
    } else if player.npc.is_none() {
        player.invulnerable_until = tick + INVULNERABLE_TICKS;
    }
    if player.hp == 0 {
        player.respawn_at = tick + RESPAWN_TICKS;
    }
}

pub(crate) fn died_this_tick(player: &Player, tick: u64) -> bool {
    player.hp == 0 && player.respawn_at == tick + RESPAWN_TICKS
}

pub(crate) fn respawn_if_due(player: &mut Player, tick: u64) -> bool {
    if player.hp != 0 || tick < player.respawn_at {
        return false;
    }
    player.hp = MAX_HP;
    if let Some(monster) = &mut player.monster {
        monster.target = None;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Monster;

    fn hit(from: u32) -> Damage {
        Damage {
            from,
            facing: Direction::Right as i32,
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
                monster: Some(Monster::default()),
                ..Default::default()
            };
            start_attack(&mut monster, 100, 10);
            apply_damage(&mut monster, hit(7), tick);
            assert_eq!(attack_phase(&monster, tick), expected, "tick {tick}");
        }
    }

    #[test]
    fn monster_respawns_at_the_deadline_without_a_chase_target() {
        let mut monster = Player {
            hp: 1,
            monster: Some(Monster::default()),
            ..Player::default()
        };
        apply_damage(&mut monster, hit(7), 100);
        assert!(!respawn_if_due(&mut monster, 159));
        assert_eq!(monster.hp, 0);
        assert!(respawn_if_due(&mut monster, 160));
        assert_eq!(monster.hp, 30);
        assert_eq!(monster.monster.as_ref().unwrap().target, None);
        assert!(!respawn_if_due(&mut monster, 161));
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
            monster: Some(Monster::default()),
            ..Player::default()
        };
        apply_damage(&mut monster, hit(4), 100);
        apply_damage(&mut monster, hit(5), 101);

        assert_eq!(monster.hp, 0);
        assert!(died_this_tick(&monster, 100));
        assert!(!died_this_tick(&monster, 101));
        assert_eq!(monster.monster.unwrap().target, Some(4));
    }
}
