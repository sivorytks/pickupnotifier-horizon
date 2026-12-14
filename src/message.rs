//! What the world's side tells the player's side, on the channel `pickupnotifier_port:pickup`.
//!
//! An item travels as its id and components rather than as a process-local key, so it reads
//! the same on a LAN guest or behind a dedicated server.

use mod_api::wire::{Reader, Writer};
use mod_api::{Components, ItemStack};

pub const CHANNEL: &str = "pickupnotifier_port:pickup";

/// What a player picked up, or the greeting that says this server reports pickups.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Hello,
    Item { stack: Stack, arrow: bool },
    Experience { value: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub id: String,
    pub count: u32,
    pub damage: Option<u32>,
    pub components: Option<Components>,
}

impl Stack {
    pub fn of(stack: &ItemStack, id: String, count: u32) -> Self {
        Self {
            id,
            count,
            damage: stack.damage_component(),
            components: stack.components().cloned(),
        }
    }
}

impl Message {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Writer::new();
        match self {
            Self::Hello => out.put(&0u8),
            Self::Item { stack, arrow } => {
                out.put(&1u8);
                out.put(&stack.id);
                out.put(&stack.count);
                out.put(&stack.damage);
                out.put(&stack.components);
                out.put(arrow);
            }
            Self::Experience { value } => {
                out.put(&2u8);
                out.put(value);
            }
        }
        out.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut input = Reader::new(bytes);
        Some(match input.take::<u8>().ok()? {
            0 => Self::Hello,
            1 => Self::Item {
                stack: Stack {
                    id: input.take().ok()?,
                    count: input.take().ok()?,
                    damage: input.take().ok()?,
                    components: input.take().ok()?,
                },
                arrow: input.take().ok()?,
            },
            2 => Self::Experience {
                value: input.take().ok()?,
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip() {
        for message in [
            Message::Hello,
            Message::Experience { value: 7 },
            Message::Item {
                stack: Stack {
                    id: "minecraft:arrow".into(),
                    count: 3,
                    damage: None,
                    components: None,
                },
                arrow: true,
            },
        ] {
            assert_eq!(Message::decode(&message.encode()), Some(message));
        }
        assert_eq!(Message::decode(&[9]), None);
        assert_eq!(Message::decode(&[]), None);
    }
}
