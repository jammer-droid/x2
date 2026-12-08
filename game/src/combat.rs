use crate::proto::Player;
use crate::visualizer::MAX_HP;

/// 공격 한 번의 피해
pub(crate) const DAMAGE: u32 = 10;
/// 맞은 플레이어가 다시 피해를 받기까지의 tick 수
const INVULNERABLE_TICKS: u64 = 20;
/// 죽은 뒤 되살아날 때까지의 tick 수
pub(crate) const RESPAWN_TICKS: u64 = 60;
/// 공격이 이어지는 tick 수. 맵 파일에 실어 클라이언트도 이 동안 그린다.
pub(crate) const ATTACK_TICKS: u64 = 8;

pub(crate) fn attacking(until: u64, tick: u64) -> bool {
    tick < until
}

pub(crate) fn started_this_tick(until: u64, tick: u64) -> bool {
    until == tick + ATTACK_TICKS
}

pub(crate) fn start_attack(until: &mut u64, tick: u64) {
    *until = tick + ATTACK_TICKS;
}

pub(crate) fn apply_damage(player: &mut Player, from: u32, tick: u64) {
    if player.hp == 0 || tick < player.invulnerable_until {
        return;
    }
    player.hp = player.hp.saturating_sub(DAMAGE);
    if let Some(monster) = &mut player.monster {
        monster.target = Some(from);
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

    #[test]
    fn monster_respawns_at_the_deadline_without_a_chase_target() {
        let mut monster = Player {
            hp: 1,
            monster: Some(Monster::default()),
            ..Player::default()
        };
        apply_damage(&mut monster, 7, 100);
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
        apply_damage(&mut player, 1, 100);
        apply_damage(&mut player, 1, 119);
        assert_eq!(player.hp, 20);
        apply_damage(&mut player, 1, 120);
        assert_eq!(player.hp, 10);
    }

    #[test]
    fn lethal_hit_marks_only_its_tick_and_keeps_the_killer() {
        let mut monster = Player {
            hp: 3,
            monster: Some(Monster::default()),
            ..Player::default()
        };
        apply_damage(&mut monster, 4, 100);
        apply_damage(&mut monster, 5, 101);

        assert_eq!(monster.hp, 0);
        assert!(died_this_tick(&monster, 100));
        assert!(!died_this_tick(&monster, 101));
        assert_eq!(monster.monster.unwrap().target, Some(4));
    }
}
