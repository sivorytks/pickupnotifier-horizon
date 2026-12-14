//! Drawing the list, a port of `DrawEntriesHandler` and `DisplayEntry`.
//!
//! The list is laid out in its own pixels and drawn at `scale`: fills, text and sprites go
//! through `gui_paint` under a scaled pose, item icons are drawn at the scaled position.

use crate::log::{Entry, Kind, Log, POP_TICKS, ROW_HEIGHT, orb_icon, short_count};
use crate::settings::{Background, Config};
use mod_api::client::hud_layout::{Blend, PoseOp};
use mod_api::{DrawContext, GuiDraw, ItemRarity, Text};
use std::borrow::Cow;

const ICON: i32 = 16;
const ICON_MARGIN: i32 = 4;
const LINE_HEIGHT: i32 = 9;

fn with_alpha(rgb: u32, alpha: f32) -> u32 {
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0) as u32;
    alpha << 24 | (rgb & 0xFF_FFFF)
}

fn name_color(entry: &Entry, config: &Config) -> u32 {
    match entry.rarity {
        _ if config.ignore_rarity => config.text_color,
        ItemRarity::Common => config.text_color,
        ItemRarity::Uncommon => 0xFF_FF55,
        ItemRarity::Rare => 0x55_FFFF,
        ItemRarity::Epic => 0xFF_55FF,
        _ => config.text_color,
    }
}

/// The row's text: inventory total, name and picked amount, mirrored on the right side.
pub fn label(entry: &Entry, config: &Config) -> String {
    let mirrored = config.corner.is_right();
    let mut parts = Vec::new();
    if config.inventory_count && matches!(entry.kind, Kind::Item(_)) {
        parts.push(format!("({})", entry.in_inventory));
    }
    if config.item_name {
        parts.push(entry.name.clone());
    }
    if config.amount_in_text && (entry.amount > 1 || entry.amount == 1 && config.single_count) {
        parts.push(if mirrored {
            format!("{}x", entry.amount)
        } else {
            format!("x{}", entry.amount)
        });
    }
    if mirrored {
        parts.reverse();
    }
    parts.join(" ")
}

struct Row<'a> {
    entry: &'a Entry,
    text: String,
    text_width: i32,
    width: i32,
}

/// Where one row goes this frame.
struct Placed {
    x: i32,
    y: i32,
    alpha: f32,
}

/// The share of the row still inside the area the list rests in.
fn covered(rect: [i32; 4], x: i32, y: i32, width: i32) -> f32 {
    let w = (x + width).min(rect[0] + rect[2]) - x.max(rect[0]);
    let h = (y + ROW_HEIGHT).min(rect[1] + rect[3]) - y.max(rect[1]);
    let area = width * ROW_HEIGHT;
    if w <= 0 || h <= 0 || area <= 0 {
        return 0.0;
    }
    (w * h) as f32 / area as f32
}

fn place(rows: &[Row], screen: [i32; 2], config: &Config, partial: f32) -> Vec<Placed> {
    let max_width = rows.iter().map(|row| row.width).max().unwrap_or(0);
    let height = ROW_HEIGHT * rows.len() as i32;
    let right = config.corner.is_right();
    let top = config.corner.is_top();
    let offset_x = (config.offset_x as f32 / config.scale) as i32;
    let offset_y = (config.offset_y as f32 / config.scale) as i32;
    let left_edge = if right {
        screen[0] - max_width - offset_x
    } else {
        offset_x
    };
    let resting_top = if top {
        offset_y
    } else {
        screen[1] - height - offset_y
    };
    let area = [left_edge, resting_top, max_width, height];

    // Rows that are leaving pull the whole list towards the screen's edge.
    let slide = if config.move_vertical {
        let gone: f32 = rows
            .iter()
            .map(|row| 1.0 - row.entry.presence(config, partial))
            .sum();
        (gone * ROW_HEIGHT as f32) as i32
    } else {
        0
    };
    let mut y = if top {
        resting_top - slide
    } else {
        resting_top + slide
    };

    rows.iter()
        .map(|row| {
            let presence = row.entry.presence(config, partial);
            let mut x = left_edge + if right { max_width - row.width } else { 0 };
            if config.move_horizontal {
                let away = (max_width as f32 * (1.0 - presence)) as i32;
                x += if right { away } else { -away };
            }
            let alpha = if !config.fade_out {
                1.0
            } else if config.move_horizontal || config.move_vertical {
                covered(area, x, y, row.width)
            } else {
                presence
            };
            let placed = Placed { x, y, alpha };
            y += ROW_HEIGHT;
            placed
        })
        .collect()
}

fn text(content: String, x: i32, y: i32, color: u32) -> GuiDraw {
    GuiDraw::Text {
        text: Text::literal(content),
        x,
        y,
        color,
        shadow: true,
    }
}

fn background(ops: &mut Vec<GuiDraw>, row: &Row, at: &Placed, config: &Config, opacity: f32) {
    match config.background {
        Background::None => {}
        Background::Chat => {
            let extra = i32::from(config.amount_on_sprite);
            ops.push(GuiDraw::Fill {
                x0: at.x - 3,
                y0: at.y,
                x1: at.x + row.width + 5,
                y1: at.y + ICON + extra,
                color: with_alpha(0, opacity * at.alpha),
            });
        }
        Background::Tooltip => {
            for sprite in ["tooltip/background", "tooltip/frame"] {
                ops.push(GuiDraw::Sprite {
                    sprite: Cow::Borrowed(sprite),
                    x: at.x - 12,
                    y: at.y + 3 - 12,
                    w: row.width + 24,
                    h: LINE_HEIGHT + 24,
                    region: None,
                    color: with_alpha(0xFF_FFFF, at.alpha),
                    blend: Blend::Textured,
                });
            }
        }
    }
}

/// Vanilla's experience orb, tinted as it pulses in the world.
fn orb(entry: &Entry, x: i32, y: i32, alpha: f32) -> GuiDraw {
    let time = entry.age as f32 / 2.0;
    let red = ((time.sin() + 1.0) * 0.5 * 255.0) as u32;
    let blue = (((time + std::f32::consts::PI * 4.0 / 3.0).sin() + 1.0) * 0.1 * 255.0) as u32;
    let frame = orb_icon(entry.amount);
    GuiDraw::Blit {
        texture: Cow::Borrowed("entity/experience/experience_orb"),
        blend: Blend::Textured,
        x,
        y,
        w: ICON,
        h: ICON,
        uv: [(frame % 4 * 16) as f32, (frame / 4 * 16) as f32],
        src: [ICON, ICON],
        tex: [64, 64],
        color: with_alpha(red << 16 | 0xFF00 | blue, alpha),
    }
}

fn scaled(scale: f32, mut ops: Vec<GuiDraw>) -> Vec<GuiDraw> {
    ops.insert(0, GuiDraw::Push(vec![PoseOp::Scale(scale, scale)]));
    ops.push(GuiDraw::Pop);
    ops
}

pub fn list(
    draw: &mut dyn DrawContext,
    log: &Log,
    config: &Config,
    partial: f32,
    background_opacity: f32,
) {
    let [width, height] = draw.size();
    let screen = [
        (width / config.scale) as i32,
        (height / config.scale) as i32,
    ];
    let mut rows: Vec<Row> = log
        .entries
        .iter()
        .map(|entry| {
            let text = label(entry, config);
            let text_width = draw.text_width(&text).ceil() as i32;
            let width = if !config.draw_sprite {
                text_width
            } else if text_width == 0 {
                ICON
            } else {
                text_width + ICON_MARGIN + ICON
            };
            Row {
                entry,
                text,
                text_width,
                width,
            }
        })
        .collect();
    // At the bottom the newest entry is on top, so the oldest leaves the screen first.
    if !config.corner.is_top() {
        rows.reverse();
    }
    let places = place(&rows, screen, config, partial);
    let mirrored = config.corner.is_right();

    let mut under = Vec::new();
    let mut over = Vec::new();
    let mut icons = Vec::new();
    for (row, at) in rows.iter().zip(&places) {
        // Vanilla draws text of no alpha as opaque, and item icons can't fade.
        if at.alpha < 0.05 {
            continue;
        }
        let icon_x = if mirrored && row.text_width != 0 {
            at.x + row.text_width + ICON_MARGIN
        } else {
            at.x
        };
        let text_x = if mirrored || !config.draw_sprite {
            at.x
        } else {
            at.x + ICON + ICON_MARGIN
        };
        background(&mut under, row, at, config, background_opacity);
        under.push(text(
            row.text.clone(),
            text_x,
            at.y + 4,
            with_alpha(name_color(row.entry, config), at.alpha),
        ));
        if !config.draw_sprite {
            continue;
        }
        match &row.entry.kind {
            Kind::Experience => under.push(orb(row.entry, icon_x, at.y, at.alpha)),
            Kind::Item(stack) => {
                icons.push((stack, icon_x, at.y, row.entry.pop));
                if config.amount_on_sprite && (row.entry.amount > 1 || config.single_count) {
                    let count = short_count(row.entry.amount);
                    let count_width = draw.text_width(&count).ceil() as i32;
                    over.push(text(
                        count,
                        icon_x + 17 - count_width,
                        at.y + LINE_HEIGHT,
                        with_alpha(0xFF_FFFF, at.alpha),
                    ));
                }
            }
        }
    }

    // A label too deep for `gui_paint` can't happen with plain text.
    let _ = draw.gui_paint(&scaled(config.scale, under));
    for (stack, x, y, pop) in icons {
        let bounce = 1.0 + 0.4 * f32::from(pop) / f32::from(POP_TICKS);
        let size = ICON as f32 * config.scale * bounce;
        let centre = [
            (x + ICON / 2) as f32 * config.scale,
            (y + ICON / 2) as f32 * config.scale,
        ];
        draw.item_stack(
            stack,
            [centre[0] - size / 2.0, centre[1] - size / 2.0],
            size,
        );
    }
    if !over.is_empty() {
        let _ = draw.gui_paint(&scaled(config.scale, over));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Corner;

    fn entry(amount: u32) -> Entry {
        let mut entry = Entry::new(Kind::Experience, "Orb".into(), amount);
        entry.remaining = 80;
        entry
    }

    #[test]
    fn labels_mirror_on_the_right() {
        let mut config = Config::default();
        assert_eq!(label(&entry(5), &config), "5x Orb");
        config.corner = Corner::BottomLeft;
        assert_eq!(label(&entry(5), &config), "Orb x5");
        config.single_count = false;
        assert_eq!(label(&entry(1), &config), "Orb");
    }

    #[test]
    fn a_resting_row_sits_in_the_corner_and_stays_opaque() {
        let config = Config::default();
        let one = entry(1);
        let rows = [Row {
            entry: &one,
            text: String::new(),
            text_width: 0,
            width: 40,
        }];
        let placed = place(&rows, [640, 360], &config, 0.0);
        assert_eq!((placed[0].x, placed[0].y), (640 - 40 - 12, 360 - 18 - 6));
        assert_eq!(placed[0].alpha, 1.0);
    }
}
