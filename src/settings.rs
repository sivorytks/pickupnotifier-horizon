//! The settings on the mod's page in Options > Mods, and their values as the mod uses them.

use crate::palette::{COLORS, WHITE};
use mod_api::{ClientHost, Registrar, SettingSpec};

/// Offset and size limits of the sliders, in the original's units.
const MAX_OFFSET: f64 = 200.0;
const MAX_DISPLAY_TIME: f64 = 600.0;
pub const TEXT_COLOR: &str = "text_color";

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

#[derive(Clone, Copy, Debug)]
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
        Self {
            include_items: true,
            include_experience: true,
            include_arrows: true,
            experience_value: true,
            disable_in_creative: false,
            guess_pickups: true,
            combine: Combine::ExcludeNamed,
            display_time: 80,
            move_horizontal: false,
            move_vertical: true,
            move_time: 20,
            fade_out: true,
            draw_sprite: true,
            text_color: 0xFF_FFFF,
            ignore_rarity: false,
            corner: Corner::BottomRight,
            offset_x: 8,
            offset_y: 4,
            max_height: 0.5,
            scale: 4.0 / 6.0,
            amount_on_sprite: false,
            amount_in_text: true,
            inventory_count: false,
            single_count: true,
            background: Background::Chat,
            item_name: true,
        }
    }
}

fn label(key: &str) -> String {
    format!("pickupnotifier.setting.{key}")
}

fn toggle(r: &mut dyn Registrar, key: &str, default: bool) {
    // A refused setting keeps its default; the game logs why.
    let _ = r.register_setting(
        SettingSpec::toggle(key, label(key), default).tooltip(format!("{}.tooltip", label(key))),
    );
}

fn choice(r: &mut dyn Registrar, key: &str, options: &[&str], default: usize) {
    let options: Vec<String> = options
        .iter()
        .map(|option| format!("pickupnotifier.option.{key}.{option}"))
        .collect();
    let _ = r.register_setting(
        SettingSpec::choice(key, label(key), options, default)
            .tooltip(format!("{}.tooltip", label(key))),
    );
}

fn range(r: &mut dyn Registrar, key: &str, min: f64, max: f64, step: f64, default: f64) {
    let _ = r.register_setting(
        SettingSpec::range(key, label(key), min, max, step, default)
            .tooltip(format!("{}.tooltip", label(key))),
    );
}

/// The button that opens the colour window. Its value is the colour's index and every value
/// reads the same, so the button never shows a stale name; see `lib.rs`.
fn text_color(r: &mut dyn Registrar) {
    let options = vec!["pickupnotifier.option.text_color.open"; COLORS.len()];
    let _ = r.register_setting(
        SettingSpec::choice(TEXT_COLOR, label(TEXT_COLOR), options, WHITE)
            .tooltip(format!("{}.tooltip", label(TEXT_COLOR))),
    );
}

pub fn text_color_index(host: &dyn ClientHost) -> usize {
    host.setting_choice(TEXT_COLOR)
        .map_or(WHITE, |index| (index as usize).min(COLORS.len() - 1))
}

/// A section heading. Horizon's settings page is one flat list with no headings of its own, so
/// this is a choice with a single option: its row names the section and clicking changes nothing.
fn section(r: &mut dyn Registrar, name: &str) {
    let key = format!("section_{name}");
    let _ = r.register_setting(SettingSpec::choice(
        key.clone(),
        label(&key),
        ["pickupnotifier.option.section"],
        0,
    ));
}

pub fn register(r: &mut dyn Registrar) {
    let d = Config::default();

    section(r, "pickups");
    toggle(r, "include_items", d.include_items);
    toggle(r, "include_experience", d.include_experience);
    toggle(r, "include_arrows", d.include_arrows);
    toggle(r, "experience_value", d.experience_value);
    toggle(r, "disable_in_creative", d.disable_in_creative);
    toggle(r, "guess_pickups", d.guess_pickups);

    section(r, "row");
    toggle(r, "draw_sprite", d.draw_sprite);
    toggle(r, "item_name", d.item_name);
    choice(r, "display_amount", &["off", "sprite", "text", "both"], 2);
    toggle(r, "single_count", d.single_count);
    toggle(r, "inventory_count", d.inventory_count);
    choice(r, "background", &["none", "chat", "tooltip"], 1);
    text_color(r);
    toggle(r, "ignore_rarity", d.ignore_rarity);

    section(r, "timing");
    choice(
        r,
        "combine_entries",
        &["always", "never", "exclude_named"],
        2,
    );
    range(r, "display_time", 0.0, MAX_DISPLAY_TIME, 10.0, 80.0);
    choice(
        r,
        "move_out",
        &["none", "horizontal", "vertical", "both"],
        2,
    );
    range(r, "move_time", 0.0, 100.0, 5.0, 20.0);
    toggle(r, "fade_out", d.fade_out);

    section(r, "layout");
    choice(
        r,
        "screen_corner",
        &["bottom_right", "bottom_left", "top_right", "top_left"],
        0,
    );
    range(r, "offset_x", 0.0, MAX_OFFSET, 1.0, 8.0);
    range(r, "offset_y", 0.0, MAX_OFFSET, 1.0, 4.0);
    range(r, "max_height", 0.1, 1.0, 0.05, 0.5);
    range(r, "display_scale", 1.0, 24.0, 1.0, 4.0);
}

pub fn read(host: &dyn ClientHost) -> Config {
    let d = Config::default();
    let flag = |key: &str, default: bool| host.setting_bool(key).unwrap_or(default);
    let pick = |key: &str, default: u32| host.setting_choice(key).unwrap_or(default);
    let number = |key: &str, default: f64| host.setting_f64(key).unwrap_or(default);
    let move_out = pick("move_out", 2);
    let amount = pick("display_amount", 2);
    Config {
        include_items: flag("include_items", d.include_items),
        include_experience: flag("include_experience", d.include_experience),
        include_arrows: flag("include_arrows", d.include_arrows),
        experience_value: flag("experience_value", d.experience_value),
        disable_in_creative: flag("disable_in_creative", d.disable_in_creative),
        guess_pickups: flag("guess_pickups", d.guess_pickups),
        combine: match pick("combine_entries", 2) {
            0 => Combine::Always,
            1 => Combine::Never,
            _ => Combine::ExcludeNamed,
        },
        display_time: number("display_time", 80.0) as i32,
        move_horizontal: move_out == 1 || move_out == 3,
        move_vertical: move_out == 2 || move_out == 3,
        move_time: number("move_time", 20.0) as i32,
        fade_out: flag("fade_out", d.fade_out),
        draw_sprite: flag("draw_sprite", d.draw_sprite),
        text_color: COLORS[text_color_index(host)].1,
        ignore_rarity: flag("ignore_rarity", d.ignore_rarity),
        corner: match pick("screen_corner", 0) {
            1 => Corner::BottomLeft,
            2 => Corner::TopRight,
            3 => Corner::TopLeft,
            _ => Corner::BottomRight,
        },
        offset_x: number("offset_x", 8.0) as i32,
        offset_y: number("offset_y", 4.0) as i32,
        max_height: number("max_height", 0.5) as f32,
        scale: number("display_scale", 4.0) as f32 / 6.0,
        amount_on_sprite: amount == 1 || amount == 3,
        amount_in_text: amount == 2 || amount == 3,
        inventory_count: flag("inventory_count", d.inventory_count),
        single_count: flag("single_count", d.single_count),
        background: match pick("background", 1) {
            0 => Background::None,
            2 => Background::Tooltip,
            _ => Background::Chat,
        },
        item_name: flag("item_name", d.item_name),
    }
}
