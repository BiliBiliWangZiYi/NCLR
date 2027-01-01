use super::connect::{Material, Pipe};
use super::routing::choices;
use crate::inventory::ItemStack;
use crate::side::Direction;
use serde::{Deserialize, Serialize};

pub const NORMAL_SPEED: f32 = 0.01;

pub const GROUP_TRIGGER: usize = 32;

pub const MAX_ITEMS: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Travelling {
    pub id: u32,
    pub stack: ItemStack,

    pub from: Direction,

    pub to: Option<Direction>,

    pub progress: f32,

    pub speed: f32,

    pub toward_center: bool,

    pub blacklist: Vec<Direction>,
    pub color: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Out {

    Leave { item: Travelling, side: Direction },

    Drop(Travelling),

    Explode,
}

pub trait Around {

    fn exits(&self) -> u8;

    fn accepts(&self, side: Direction, stack: &ItemStack) -> bool;

    fn filters(&self) -> &[Option<ItemStack>] {
        &[]
    }

    fn random(&mut self, below: u32) -> u32;
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ItemPipe {
    pub items: Vec<Travelling>,
    pub next_id: u32,
}

pub fn readjust(pipe: Pipe, speed: f32) -> f32 {
    match pipe.material {

        Material::Gold => (speed.max(NORMAL_SPEED) * 2.0).min(NORMAL_SPEED * 30.0),

        Material::Stone => slow(speed, NORMAL_SPEED / 2.0),

        _ => slow(speed, NORMAL_SPEED),
    }
}

fn slow(speed: f32, step: f32) -> f32 {
    let slowed = if speed > NORMAL_SPEED {
        speed - step
    } else {
        speed
    };
    slowed.max(NORMAL_SPEED)
}

impl ItemPipe {

    pub fn enter(&mut self, stack: ItemStack, from: Direction, speed: f32) {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.items.push(Travelling {
            id,
            stack,
            from,
            to: None,
            progress: 0.0,
            speed,
            toward_center: true,
            blacklist: vec![from],
            color: None,
        });
        if self.items.len() > GROUP_TRIGGER {
            self.group();
        }
    }

    pub fn reverse(&mut self, mut item: Travelling) {
        let back = item.to.take().unwrap_or(item.from);
        item.from = back;
        item.progress = 0.0;
        item.toward_center = true;
        if !item.blacklist.contains(&back) {
            item.blacklist.push(back);
        }
        self.items.push(item);
    }

    fn group(&mut self) {
        let mut merged: Vec<Travelling> = Vec::with_capacity(self.items.len());
        for item in std::mem::take(&mut self.items) {
            let target = merged.iter_mut().find(|kept| {
                kept.stack.can_merge(&item.stack)
                    && kept.stack.count + item.stack.count < kept.stack.max_stack_size
            });
            match target {
                Some(kept) => kept.stack.count += item.stack.count,
                None => merged.push(item),
            }
        }
        self.items = merged;
    }

    pub fn tick(&mut self, pipe: Pipe, around: &mut dyn Around) -> Vec<Out> {
        let mut out = Vec::new();
        let mut kept = Vec::with_capacity(self.items.len());
        for mut item in std::mem::take(&mut self.items) {

            if item.progress <= 0.0 {
                item.speed = readjust(pipe, item.speed);
                let exits = around.exits();
                let accepts = |side| around.accepts(side, &item.stack);
                let picks = choices(pipe, &item, exits, accepts, around.filters());
                item.to = match picks.len() as u32 {
                    0 => None,
                    n => picks.get(around.random(n) as usize).copied(),
                };
            }
            item.progress += item.speed;
            if item.toward_center {
                if item.progress < 0.5 {
                    kept.push(item);
                    continue;
                }
                item.progress = 0.5;
                item.toward_center = false;
                if pipe.material == Material::Void {

                } else if item.to.is_some() {
                    kept.push(item);
                } else {
                    out.push(Out::Drop(item));
                }
            } else if item.progress < 1.0 {
                kept.push(item);
            } else {
                item.progress = 1.0;
                match item.to {
                    Some(side) => out.push(Out::Leave { item, side }),
                    None => out.push(Out::Drop(item)),
                }
            }
        }
        self.items = kept;
        if self.items.len() > MAX_ITEMS {
            self.items.clear();
            out.push(Out::Explode);
        }
        out
    }
}
