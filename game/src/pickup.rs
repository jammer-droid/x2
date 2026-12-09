use prost::Message;
use prost::bytes::Bytes;
use x2::world::{StepOutput, View};

use crate::behavior::nearest_living;
use crate::proto::{Heal, Item, MessageContent, Player, message_content, player};

pub(crate) fn drop_content() -> Bytes {
    Player {
        kind: Some(player::Kind::Item(Item::default())),
        ..Default::default()
    }
    .encode_to_vec()
    .into()
}

pub(crate) fn step(item: &mut Item, x: f32, y: f32, view: &View<Player>, out: &mut StepOutput) {
    if item.consumed {
        return;
    }
    if let Some((_, id, _, _)) = nearest_living(view, x, y, 0.5, Player::is_player) {
        let heal = MessageContent {
            kind: Some(message_content::Kind::Heal(Heal {})),
        };
        out.messages.push((id, heal.encode_to_vec().into()));
        out.despawn = true;
    } else {
        item.age += 1;
        out.despawn = item.age >= 600;
    }
    item.consumed = out.despawn;
}
