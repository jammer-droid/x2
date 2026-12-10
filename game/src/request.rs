//! 게임이 받아들이는 spawn, 입력, 메시지와 출처별 허용 규칙.

use prost::Message;
use prost::bytes::Bytes;

use crate::combat::{self, Attack};
use crate::map::hash;
use crate::proto::message_content::Kind;
use crate::proto::player::Kind as EntityKind;
use crate::proto::{Direction, MessageContent, Move, Npc, Player, PlayerInput};

impl Player {
    pub(crate) fn is_player(&self) -> bool {
        self.kind.is_none()
    }

    pub(crate) fn is_npc(&self) -> bool {
        matches!(self.kind, Some(EntityKind::Npc(_)))
    }

    pub(crate) fn monster(&self) -> Option<&crate::proto::Monster> {
        match &self.kind {
            Some(EntityKind::Monster(m)) => Some(m),
            _ => None,
        }
    }

    pub(crate) fn is_monster(&self) -> bool {
        self.monster().is_some()
    }
}

/// 클라이언트가 보낸 종류와 스프라이트만 읽는다. NPC의 집이나 순회 경로는 spawn 자리에서 정한다.
/// 집 둘레 NPC의 난수는 위치에서 정한다. 서버가 요청하면 내용에 적힌 entity를 만든다.
pub(crate) fn spawn(x: f32, y: f32, content: Bytes, from_client: bool, nickname: String) -> Player {
    let request = Player::decode(content).unwrap_or_default();
    let mut player = if !from_client {
        request
    } else if let Some(EntityKind::Npc(npc)) = request.kind {
        Player {
            sprite: request.sprite,
            kind: Some(EntityKind::Npc(if npc.patrol.is_some() {
                Npc {
                    patrol: Some(crate::map::nearest_patrol(x, y)),
                    ..Default::default()
                }
            } else {
                Npc {
                    home_x: x,
                    home_y: y,
                    seed: hash(x.to_bits() as i32, y.to_bits() as i32) | 1,
                    ..Default::default()
                }
            })),
            ..Default::default()
        }
    } else {
        Player {
            facing: Direction::Down as i32,
            sprite: request.sprite,
            ..Default::default()
        }
    };
    player.nickname = nickname;
    if !matches!(
        player.kind,
        Some(EntityKind::Item(_) | EntityKind::Projectile(_))
    ) {
        player.hp = player.max_hp();
        player.placing = true;
    }
    player
}

/// 입력의 방향을 플레이어에 적고, 걸으면 그쪽을 본다. 풀지 못한 입력은 버린다.
pub(crate) fn input(player: &mut Player, content: Bytes) {
    if let Ok(input) = PlayerInput::decode(content) {
        player.direction = input.direction;
        if input.direction != Direction::None as i32 {
            player.facing = input.direction;
        }
    }
}

/// 클라이언트는 공격 메시지와, NPC에게 이동 메시지만 보낼 수 있다. 공격 메시지를 받으면 tick부터 ATTACK_TICKS 동안 공격한다. 공격이 끝나기 전이나 죽은 동안 닿은 것은 버린다.
/// 이동 메시지를 받은 NPC는 집을 그 자리로 바꾼다. 피해 메시지가 오면 그만큼 HP를 잃고 0이 되면 되살아날 수 있는 가장 이른 tick을 정한다. 죽었거나 무적인 동안 닿은 피해는 버린다.
/// 몬스터는 피해 메시지의 때린 entity를 쫓는 대상으로 적는다. 결과 메시지를 받으면 그 경험치를 더한다. 풀지 못한 내용은 버린다.
pub(crate) fn message(player: &mut Player, content: Bytes, from_client: bool, tick: u64) {
    let Ok(MessageContent { kind: Some(kind) }) = MessageContent::decode(content) else {
        return;
    };
    match kind {
        Kind::Attack(_) if !matches!(&player.kind, Some(EntityKind::Npc(n)) if n.patrol.is_some()) => {
            combat::start(player, tick, Attack::Requested)
        }
        Kind::Move(Move { x, y }) if from_client => {
            if let Some(EntityKind::Npc(npc)) = &mut player.kind
                && npc.patrol.is_none()
            {
                (npc.home_x, npc.home_y, npc.ticks) = (x, y, 0);
            }
        }
        effect if !from_client => combat::receive(player, effect, tick),
        _ => {}
    }
}
