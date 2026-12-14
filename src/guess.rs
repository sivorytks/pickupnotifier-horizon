//! For servers without the mod: guessing pickups from what the inventory gained.
//!
//! It is inexact by nature. Anything that adds items while no screen is open counts as a
//! pickup (`/give`, swapping back from the off hand, unequipping by right click).

use mod_api::ItemStack;

/// Ticks to wait after joining, respawning or closing a screen before counting again.
const SETTLE_TICKS: u32 = 10;
/// Ticks a fresh join waits for the server's greeting before guessing.
const JOIN_TICKS: u32 = 60;

pub struct Guess {
    before: Vec<ItemStack>,
    wait: u32,
}

impl Default for Guess {
    fn default() -> Self {
        Self {
            before: Vec::new(),
            wait: JOIN_TICKS,
        }
    }
}

impl Guess {
    /// Forget the inventory: the player joined or respawned.
    pub fn reset(&mut self) {
        self.before.clear();
        self.wait = JOIN_TICKS;
    }

    /// The gains since the last tick. `busy` is set while a screen is open.
    pub fn tick(&mut self, now: Vec<ItemStack>, busy: bool) -> Vec<ItemStack> {
        if busy {
            self.wait = self.wait.max(SETTLE_TICKS);
        }
        let quiet = self.wait == 0;
        self.wait = self.wait.saturating_sub(1);
        let now = totals(now);
        let gained = if quiet {
            gains(&self.before, &now)
        } else {
            Vec::new()
        };
        self.before = now;
        gained
    }
}

/// One stack per kind of item, holding how many the inventory has of it.
fn totals(stacks: Vec<ItemStack>) -> Vec<ItemStack> {
    let mut totals: Vec<ItemStack> = Vec::new();
    for stack in stacks {
        match totals
            .iter_mut()
            .find(|total| total.is_stackable_with(&stack))
        {
            Some(total) => {
                let _ = total.grow(stack.count());
            }
            None => totals.push(stack),
        }
    }
    totals
}

fn gains(before: &[ItemStack], now: &[ItemStack]) -> Vec<ItemStack> {
    now.iter()
        .filter_map(|stack| {
            let had = before
                .iter()
                .find(|old| old.is_stackable_with(stack))
                .map_or(0, ItemStack::count);
            let mut gain = stack.clone();
            gain.set_count(stack.count().checked_sub(had)?).ok()?;
            Some(gain)
        })
        .collect()
}
