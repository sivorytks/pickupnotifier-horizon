//! The text colour window over the settings page: vanilla's sixteen chat colours, the ones the
//! original offers, with a sample row.

use mod_api::{DrawContext, Text};

/// Name (for the translation key) and colour, in the order of vanilla's formatting codes.
pub const COLORS: [(&str, u32); 16] = [
    ("black", 0x00_0000),
    ("dark_blue", 0x00_00AA),
    ("dark_green", 0x00_AA00),
    ("dark_aqua", 0x00_AAAA),
    ("dark_red", 0xAA_0000),
    ("dark_purple", 0xAA_00AA),
    ("gold", 0xFF_AA00),
    ("gray", 0xAA_AAAA),
    ("dark_gray", 0x55_5555),
    ("blue", 0x55_55FF),
    ("green", 0x55_FF55),
    ("aqua", 0x55_FFFF),
    ("red", 0xFF_5555),
    ("light_purple", 0xFF_55FF),
    ("yellow", 0xFF_FF55),
    ("white", 0xFF_FFFF),
];
pub const WHITE: usize = 15;

const COLUMNS: usize = 8;
const CELL: f32 = 20.0;
const GAP: f32 = 4.0;
const PADDING: f32 = 10.0;
const WIDTH: f32 = COLUMNS as f32 * CELL + (COLUMNS - 1) as f32 * GAP + 2.0 * PADDING;
const HEIGHT: f32 = 140.0;

/// What a click at some point of the window means.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Color(usize),
    Done,
    /// On the window but on nothing.
    Panel,
    Outside,
}

fn contains(rect: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

fn panel(screen: [f32; 2]) -> [f32; 4] {
    [
        ((screen[0] - WIDTH) / 2.0).floor(),
        ((screen[1] - HEIGHT) / 2.0).floor(),
        WIDTH,
        HEIGHT,
    ]
}

fn swatch(screen: [f32; 2], index: usize) -> [f32; 4] {
    let [x, y, ..] = panel(screen);
    [
        x + PADDING + (index % COLUMNS) as f32 * (CELL + GAP),
        y + 24.0 + (index / COLUMNS) as f32 * (CELL + GAP),
        CELL,
        CELL,
    ]
}

fn done(screen: [f32; 2]) -> [f32; 4] {
    let [x, y, w, h] = panel(screen);
    [x + (w - 100.0) / 2.0, y + h - PADDING - 20.0, 100.0, 20.0]
}

pub fn hit(screen: [f32; 2], at: [f32; 2]) -> Hit {
    if let Some(index) = (0..COLORS.len()).find(|&i| contains(swatch(screen, i), at)) {
        Hit::Color(index)
    } else if contains(done(screen), at) {
        Hit::Done
    } else if contains(panel(screen), at) {
        Hit::Panel
    } else {
        Hit::Outside
    }
}

/// The words the window shows, in the player's language.
pub struct Labels {
    pub title: String,
    pub done: String,
    /// The selected or hovered colour's name.
    pub names: [String; 16],
    pub sample: String,
}

fn centred(draw: &mut dyn DrawContext, text: &str, middle: f32, y: f32, color: u32) {
    let width = draw.text_width(text);
    draw.text(text, [(middle - width / 2.0).floor(), y], color, true);
}

pub fn draw(draw: &mut dyn DrawContext, mouse: [f32; 2], selected: usize, labels: &Labels) {
    let screen = draw.size();
    let [x, y, w, h] = panel(screen);
    let middle = x + w / 2.0;
    draw.fill([0.0, 0.0, screen[0], screen[1]], 0xA000_0000);
    // A bordered dark panel, as vanilla's list and tooltip boxes are.
    draw.fill([x - 2.0, y - 2.0, w + 4.0, h + 4.0], 0xFF00_0000);
    draw.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], 0xFFA0_A0A0);
    draw.fill([x, y, w, h], 0xFF20_2020);
    centred(draw, &labels.title, middle, y + 8.0, 0xFFFF_FFFF);

    let hovered = match hit(screen, mouse) {
        Hit::Color(index) => Some(index),
        _ => None,
    };
    for (index, (_, rgb)) in COLORS.iter().enumerate() {
        let [sx, sy, size, _] = swatch(screen, index);
        // White frame for the chosen colour, grey under the pointer, as a hotbar slot.
        let frame = if index == selected {
            0xFFFF_FFFF
        } else if hovered == Some(index) {
            0xFFA0_A0A0
        } else {
            0xFF00_0000
        };
        draw.fill([sx - 1.0, sy - 1.0, size + 2.0, size + 2.0], frame);
        draw.fill(
            [sx + 1.0, sy + 1.0, size - 2.0, size - 2.0],
            0xFF00_0000 | rgb,
        );
    }

    let shown = hovered.unwrap_or(selected).min(COLORS.len() - 1);
    let rows_end = y + 24.0 + 2.0 * CELL + GAP;
    centred(
        draw,
        &labels.names[shown],
        middle,
        rows_end + 7.0,
        0xFFA0_A0A0,
    );
    // The sample sits on the chat background the list itself uses.
    let sample_width = draw.text_width(&labels.sample);
    let left = (middle - sample_width / 2.0).floor();
    draw.fill(
        [left - 3.0, rows_end + 20.0, sample_width + 6.0, 14.0],
        0x8000_0000,
    );
    draw.text(
        &labels.sample,
        [left, rows_end + 23.0],
        0xFF00_0000 | COLORS[shown].1,
        true,
    );

    let button = done(screen);
    // A plain label can't be too deep to draw.
    let _ = draw.widget_button(
        button,
        &Text::literal(labels.done.clone()),
        true,
        contains(button, mouse),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: [f32; 2] = [427.0, 240.0];

    #[test]
    fn every_colour_and_the_button_can_be_clicked() {
        for index in 0..COLORS.len() {
            let [x, y, w, h] = swatch(SCREEN, index);
            assert_eq!(hit(SCREEN, [x + w / 2.0, y + h / 2.0]), Hit::Color(index));
        }
        let [x, y, ..] = done(SCREEN);
        assert_eq!(hit(SCREEN, [x + 1.0, y + 1.0]), Hit::Done);
        assert_eq!(hit(SCREEN, [1.0, 1.0]), Hit::Outside);
        let [x, y, ..] = panel(SCREEN);
        assert_eq!(hit(SCREEN, [x + 1.0, y + 1.0]), Hit::Panel);
    }
}
