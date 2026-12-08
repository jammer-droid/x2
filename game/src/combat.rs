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
