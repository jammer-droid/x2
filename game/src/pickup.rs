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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use x2::world::Entity;

    #[test]
    fn an_unclaimed_drop_disappears_on_its_600th_tick() {
        let Some(player::Kind::Item(mut item)) = Player::decode(drop_content()).unwrap().kind
        else {
            panic!("expected a dropped item")
        };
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
            step(
                &mut item,
                32.,
                40.,
                &View::new(&world, 100 + elapsed),
                &mut out,
            );
            assert_eq!(out.despawn, elapsed == 600);
            assert!(out.messages.is_empty());
        }
    }
}
