//! The mod's options: what they are, their values, the file that keeps them
//! (`config/pickupnotifier_port.txt`) and the form the rest of the mod reads them in.

use crate::palette::{COLORS, WHITE};

/// The file in the game's `config/` folder.
pub const FILE: &str = "pickupnotifier_port.txt";

pub const TABS: [&str; 4] = ["pickups", "row", "timing", "layout"];

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Toggle(bool),
    /// Names of the choices and the index of the default.
    Choice(&'static [&'static str], usize),
    Range {
        min: f64,
        max: f64,
        step: f64,
        default: f64,
    },
    /// One of the palette's colours.
    Color(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Setting {
    pub key: &'static str,
    /// Index into [`TABS`].
    pub tab: usize,
    pub kind: Kind,
}

const fn setting(key: &'static str, tab: usize, kind: Kind) -> Setting {
    Setting { key, tab, kind }
}

const fn range(min: f64, max: f64, step: f64, default: f64) -> Kind {
    Kind::Range {
        min,
        max,
        step,
        default,
    }
}

/// Every option, in the order each tab shows them.
pub const OPTIONS: [Setting; 24] = [
    setting("include_items", 0, Kind::Toggle(true)),
    setting("include_experience", 0, Kind::Toggle(true)),
    setting("include_arrows", 0, Kind::Toggle(true)),
    setting("experience_value", 0, Kind::Toggle(true)),
    setting("disable_in_creative", 0, Kind::Toggle(false)),
    setting("guess_pickups", 0, Kind::Toggle(true)),
    setting("draw_sprite", 1, Kind::Toggle(true)),
    setting("item_name", 1, Kind::Toggle(true)),
    setting(
        "display_amount",
        1,
        Kind::Choice(&["off", "sprite", "text", "both"], 2),
    ),
    setting("single_count", 1, Kind::Toggle(true)),
    setting("inventory_count", 1, Kind::Toggle(false)),
    setting(
        "background",
        1,
        Kind::Choice(&["none", "chat", "tooltip"], 1),
    ),
    setting("text_color", 1, Kind::Color(WHITE)),
    setting("ignore_rarity", 1, Kind::Toggle(false)),
    setting(
        "combine_entries",
        2,
        Kind::Choice(&["always", "never", "exclude_named"], 2),
    ),
    setting("display_time", 2, range(0.0, 600.0, 10.0, 80.0)),
    setting(
        "move_out",
        2,
        Kind::Choice(&["none", "horizontal", "vertical", "both"], 2),
    ),
    setting("move_time", 2, range(0.0, 100.0, 5.0, 20.0)),
    setting("fade_out", 2, Kind::Toggle(true)),
    setting(
        "screen_corner",
        3,
        Kind::Choice(&["bottom_right", "bottom_left", "top_right", "top_left"], 0),
    ),
    setting("offset_x", 3, range(0.0, 200.0, 1.0, 8.0)),
    setting("offset_y", 3, range(0.0, 200.0, 1.0, 4.0)),
    setting("max_height", 3, range(0.1, 1.0, 0.05, 0.5)),
    setting("display_scale", 3, range(1.0, 24.0, 1.0, 4.0)),
];

fn default_of(kind: Kind) -> f64 {
    match kind {
        Kind::Toggle(on) => f64::from(u8::from(on)),
        Kind::Choice(_, index) | Kind::Color(index) => index as f64,
        Kind::Range { default, .. } => default,
    }
}

/// The nearest value a slider can stop at.
pub fn snap(value: f64, min: f64, max: f64, step: f64) -> f64 {
    let stepped = min + ((value - min) / step).round() * step;
    // Keep two decimals, so 0.1 + 8 * 0.05 reads 0.5.
    ((stepped.clamp(min, max)) * 100.0).round() / 100.0
}

/// The value of every option, in the order of [`OPTIONS`]: 0 or 1 for a toggle, an index for
/// a choice or colour, the number for a range.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Values(pub [f64; OPTIONS.len()]);

impl Default for Values {
    fn default() -> Self {
        Self(OPTIONS.map(|option| default_of(option.kind)))
    }
}

fn index_of(key: &str) -> Option<usize> {
    OPTIONS.iter().position(|option| option.key == key)
}

impl Values {
    pub fn get(&self, key: &str) -> f64 {
        index_of(key).map_or(0.0, |index| self.0[index])
    }

    fn flag(&self, key: &str) -> bool {
        self.get(key) != 0.0
    }

    /// The next choice, toggle state or slider stop, or the previous one.
    pub fn step(&mut self, index: usize, back: bool) {
        let count = match OPTIONS[index].kind {
            Kind::Toggle(_) => 2,
            Kind::Choice(names, _) => names.len(),
            Kind::Color(_) => COLORS.len(),
            Kind::Range { min, max, step, .. } => {
                let by = if back { -step } else { step };
                self.0[index] = snap(self.0[index] + by, min, max, step);
                return;
            }
        };
        let by = if back { count - 1 } else { 1 };
        self.0[index] = ((self.0[index] as usize + by) % count) as f64;
    }

    /// One `key=value` line an option, with words for toggles, choices and colours.
    pub fn serialize(&self) -> String {
        let mut text = String::from("# Pick Up Notifier settings, also changed in the game.\n");
        for (option, &value) in OPTIONS.iter().zip(&self.0) {
            let written = match option.kind {
                Kind::Toggle(_) => (value != 0.0).to_string(),
                Kind::Choice(names, _) => names[value as usize].to_string(),
                Kind::Color(_) => COLORS[value as usize].0.to_string(),
                Kind::Range { .. } => value.to_string(),
            };
            text.push_str(&format!("{}={written}\n", option.key));
        }
        text
    }

    /// Lines that don't read keep the default.
    pub fn parse(text: &str) -> Self {
        let mut values = Self::default();
        for line in text.lines() {
            let Some((key, written)) = line.split_once('=') else {
                continue;
            };
            let Some(index) = index_of(key.trim()) else {
                continue;
            };
            let written = written.trim();
            let value = match OPTIONS[index].kind {
                Kind::Toggle(_) => written.parse::<bool>().ok().map(|on| u8::from(on).into()),
                Kind::Choice(names, _) => {
                    names.iter().position(|&n| n == written).map(|i| i as f64)
                }
                Kind::Color(_) => COLORS
                    .iter()
                    .position(|(name, _)| *name == written)
                    .map(|i| i as f64),
                Kind::Range { min, max, step, .. } => written
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .map(|v| snap(v, min, max, step)),
            };
            if let Some(value) = value {
                values.0[index] = value;
            }
        }
        values
    }

    pub fn config(&self) -> Config {
        let move_out = self.get("move_out") as u32;
        let amount = self.get("display_amount") as u32;
        Config {
            include_items: self.flag("include_items"),
            include_experience: self.flag("include_experience"),
            include_arrows: self.flag("include_arrows"),
            experience_value: self.flag("experience_value"),
            disable_in_creative: self.flag("disable_in_creative"),
            guess_pickups: self.flag("guess_pickups"),
            combine: match self.get("combine_entries") as u32 {
                0 => Combine::Always,
                1 => Combine::Never,
                _ => Combine::ExcludeNamed,
            },
            display_time: self.get("display_time") as i32,
            move_horizontal: move_out == 1 || move_out == 3,
            move_vertical: move_out == 2 || move_out == 3,
            move_time: self.get("move_time") as i32,
            fade_out: self.flag("fade_out"),
            draw_sprite: self.flag("draw_sprite"),
            text_color: COLORS[self.get("text_color") as usize].1,
            ignore_rarity: self.flag("ignore_rarity"),
            corner: match self.get("screen_corner") as u32 {
                1 => Corner::BottomLeft,
                2 => Corner::TopRight,
                3 => Corner::TopLeft,
                _ => Corner::BottomRight,
            },
            offset_x: self.get("offset_x") as i32,
            offset_y: self.get("offset_y") as i32,
            max_height: self.get("max_height") as f32,
            scale: self.get("display_scale") as f32 / 6.0,
            amount_on_sprite: amount == 1 || amount == 3,
            amount_in_text: amount == 2 || amount == 3,
            inventory_count: self.flag("inventory_count"),
            single_count: self.flag("single_count"),
            background: match self.get("background") as u32 {
                0 => Background::None,
                2 => Background::Tooltip,
                _ => Background::Chat,
            },
            item_name: self.flag("item_name"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Combine {
    Always,
    Never,
    #[default]
    ExcludeNamed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Corner {
    #[default]
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
}

impl Corner {
    pub fn is_right(self) -> bool {
        matches!(self, Self::BottomRight | Self::TopRight)
    }

    pub fn is_top(self) -> bool {
        matches!(self, Self::TopRight | Self::TopLeft)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Background {
    None,
    #[default]
    Chat,
    Tooltip,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    pub include_items: bool,
    pub include_experience: bool,
    pub include_arrows: bool,
    pub experience_value: bool,
    pub disable_in_creative: bool,
    pub guess_pickups: bool,
    pub combine: Combine,
    /// Ticks an entry stays; 0 keeps it until the room is needed.
    pub display_time: i32,
    pub move_horizontal: bool,
    pub move_vertical: bool,
    pub move_time: i32,
    pub fade_out: bool,
    pub draw_sprite: bool,
    pub text_color: u32,
    pub ignore_rarity: bool,
    pub corner: Corner,
    pub offset_x: i32,
    pub offset_y: i32,
    pub max_height: f32,
    pub scale: f32,
    pub amount_on_sprite: bool,
    pub amount_in_text: bool,
    pub inventory_count: bool,
    pub single_count: bool,
    pub background: Background,
    pub item_name: bool,
}

impl Default for Config {
    fn default() -> Self {
        Values::default().config()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_round_trips() {
        let mut values = Values::default();
        for index in 0..OPTIONS.len() {
            values.step(index, false);
        }
        assert_ne!(values, Values::default());
        assert_eq!(Values::parse(&values.serialize()), values);
    }

    #[test]
    fn bad_lines_keep_the_default_and_numbers_are_clamped() {
        let values = Values::parse(
            "nonsense\nbackground=blue\noffset_x=9999\nmax_height=0.52\nfade_out=false\n",
        );
        assert_eq!(values.get("background"), 1.0);
        assert_eq!(values.get("offset_x"), 200.0);
        assert_eq!(values.get("max_height"), 0.5);
        assert_eq!(values.get("fade_out"), 0.0);
    }

    #[test]
    fn steps_wrap_both_ways() {
        let mut values = Values::default();
        let corner = index_of("screen_corner").unwrap();
        values.step(corner, true);
        assert_eq!(values.get("screen_corner"), 3.0);
        values.step(corner, false);
        assert_eq!(values.get("screen_corner"), 0.0);
    }

    #[test]
    fn each_tab_fits_two_columns_of_four() {
        for tab in 0..TABS.len() {
            let count = OPTIONS.iter().filter(|o| o.tab == tab).count();
            assert!((1..=8).contains(&count), "tab {tab} has {count}");
        }
    }
}
