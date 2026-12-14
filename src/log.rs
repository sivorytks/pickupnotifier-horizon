//! The list of recent pickups: adding, merging and ageing entries. No game calls here.

use crate::settings::{Combine, Config};
use mod_api::{ItemRarity, ItemStack};

/// Height of one row, in the list's own pixels.
pub const ROW_HEIGHT: i32 = 18;
/// Ticks the icon of a new or merged entry bounces.
pub const POP_TICKS: u8 = 5;

#[derive(Clone, Debug)]
pub enum Kind {
    Item(ItemStack),
    Experience,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub kind: Kind,
    pub name: String,
    pub rarity: ItemRarity,
    pub enchanted: bool,
    pub amount: u32,
    pub remaining: i32,
    pub pop: u8,
    /// Ticks the entry's experience orb has animated.
    pub age: u32,
    /// Items of this kind in the inventory, refreshed each tick while shown.
    pub in_inventory: u32,
}

impl Entry {
    pub fn new(kind: Kind, name: String, amount: u32) -> Self {
        Self {
            kind,
            name,
            rarity: ItemRarity::Common,
            enchanted: false,
            amount,
            remaining: 0,
            pop: 0,
            age: 0,
            in_inventory: 0,
        }
    }

    fn merges_with(&self, other: &Self, combine: Combine) -> bool {
        if combine == Combine::Never {
            return false;
        }
        match (&self.kind, &other.kind) {
            (Kind::Experience, Kind::Experience) => true,
            (Kind::Item(mine), Kind::Item(theirs)) => {
                mine.same_item(theirs)
                    && self.rarity == other.rarity
                    && self.enchanted == other.enchanted
                    && (combine == Combine::Always || self.name == other.name)
            }
            _ => false,
        }
    }

    /// How far the entry is still on screen: 1 while it rests, 0 once it has left.
    pub fn presence(&self, config: &Config, partial: f32) -> f32 {
        if config.display_time == 0 {
            return 1.0;
        }
        let left = self.remaining as f32 - partial;
        let move_time = config.move_time.min(config.display_time);
        if move_time <= 0 {
            return if left > 0.0 { 1.0 } else { 0.0 };
        }
        (left / move_time as f32).clamp(0.0, 1.0)
    }
}

/// Oldest entry first.
#[derive(Debug, Default)]
pub struct Log {
    pub entries: Vec<Entry>,
}

impl Log {
    /// Adds a pickup, merging it into a matching entry and dropping the oldest past `capacity`.
    pub fn add(&mut self, mut entry: Entry, config: &Config, capacity: usize) {
        entry.remaining = config.display_time;
        entry.pop = POP_TICKS;
        if let Some(at) = self
            .entries
            .iter()
            .position(|old| entry.merges_with(old, config.combine))
        {
            let old = self.entries.remove(at);
            entry.amount = entry.amount.saturating_add(old.amount);
            entry.age = old.age;
        }
        while !self.entries.is_empty() && self.entries.len() >= capacity.max(1) {
            self.entries.remove(0);
        }
        self.entries.push(entry);
    }

    pub fn tick(&mut self, config: &Config) {
        for entry in &mut self.entries {
            entry.remaining = (entry.remaining - 1).max(0);
            entry.pop = entry.pop.saturating_sub(1);
            entry.age = entry.age.wrapping_add(1);
        }
        if config.display_time != 0 {
            self.entries.retain(|entry| entry.remaining > 0);
        }
    }
}

/// Rows that fit a GUI `height` pixels tall, as the original counts them.
pub fn capacity(height: f32, config: &Config) -> usize {
    let scaled = (height / config.scale) as i32;
    let rows = (scaled as f32 * config.max_height / ROW_HEIGHT as f32) as i32 - 1;
    rows.max(1) as usize
}

/// A count as the icon shows it: 1K, 2M, 3B.
pub fn short_count(value: u32) -> String {
    match value {
        1_000_000_000.. => format!("{}B", value / 1_000_000_000),
        1_000_000.. => format!("{}M", value / 1_000_000),
        1_000.. => format!("{}K", value / 1_000),
        _ => value.to_string(),
    }
}

/// The orb picture of vanilla's sheet for an amount of experience.
pub fn orb_icon(amount: u32) -> u32 {
    const STEPS: [u32; 10] = [3, 7, 17, 37, 73, 149, 307, 617, 1237, 2477];
    STEPS.iter().filter(|&&step| amount >= step).count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xp(amount: u32) -> Entry {
        Entry::new(Kind::Experience, "Experience Orb".into(), amount)
    }

    #[test]
    fn matching_entries_merge_and_restart_their_time() {
        let config = Config::default();
        let mut log = Log::default();
        log.add(xp(3), &config, 10);
        log.tick(&config);
        log.add(xp(4), &config, 10);
        assert_eq!(log.entries.len(), 1);
        assert_eq!(log.entries[0].amount, 7);
        assert_eq!(log.entries[0].remaining, config.display_time);
    }

    #[test]
    fn never_combining_keeps_rows_and_drops_the_oldest() {
        let config = Config {
            combine: Combine::Never,
            ..Config::default()
        };
        let mut log = Log::default();
        for amount in 1..=4 {
            log.add(xp(amount), &config, 3);
        }
        let amounts: Vec<u32> = log.entries.iter().map(|e| e.amount).collect();
        assert_eq!(amounts, [2, 3, 4]);
    }

    #[test]
    fn entries_leave_after_their_time_unless_it_is_zero() {
        let mut config = Config::default();
        let mut log = Log::default();
        log.add(xp(1), &config, 3);
        for _ in 0..config.display_time {
            log.tick(&config);
        }
        assert!(log.entries.is_empty());
        config.display_time = 0;
        log.add(xp(1), &config, 3);
        log.tick(&config);
        assert_eq!(log.entries.len(), 1);
        assert_eq!(log.entries[0].presence(&config, 0.5), 1.0);
    }

    #[test]
    fn counts_and_orbs() {
        assert_eq!(short_count(999), "999");
        assert_eq!(short_count(12_500), "12K");
        assert_eq!(orb_icon(1), 0);
        assert_eq!(orb_icon(3), 1);
        assert_eq!(orb_icon(5000), 10);
    }

    #[test]
    fn capacity_follows_the_screen() {
        let config = Config::default();
        assert_eq!(capacity(360.0, &config), 14);
        assert_eq!(capacity(1.0, &config), 1);
    }
}
