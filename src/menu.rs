//! The settings window: four tabs of buttons and sliders drawn with vanilla's sprites, over the
//! mod's page in Options > Mods.

use crate::palette::COLORS;
use crate::settings::{Kind, OPTIONS, TABS, Values};
use mod_api::{ClientHost, DrawContext, Text};

const WIDTH: f32 = 312.0;
const HEIGHT: f32 = 176.0;
const PADDING: f32 = 8.0;
const COLUMN: f32 = 146.0;
const GAP: f32 = 4.0;
const ROW: f32 = 24.0;
const TAB_WIDTH: f32 = (WIDTH - 2.0 * PADDING) / TABS.len() as f32;
const HANDLE: f32 = 8.0;
const TOOLTIP_WIDTH: f32 = 170.0;

/// The open window.
#[derive(Clone, Copy, Default)]
pub struct Menu {
    /// The screen it was opened over; empty until first drawn.
    pub over: &'static str,
    pub tab: usize,
    /// The GUI size it was last drawn at.
    pub screen: [f32; 2],
    /// The slider being dragged.
    pub dragging: Option<usize>,
    /// The colour window is open on top.
    pub palette: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Tab(usize),
    /// An option, by its index in [`OPTIONS`].
    Option(usize),
    Reset,
    Done,
    Nothing,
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

fn tab_rect(screen: [f32; 2], tab: usize) -> [f32; 4] {
    let [x, y, ..] = panel(screen);
    [
        x + PADDING + tab as f32 * TAB_WIDTH,
        y + 20.0,
        TAB_WIDTH,
        22.0,
    ]
}

/// The rectangle of the `place`th control of a tab, two to a row.
fn cell(screen: [f32; 2], place: usize) -> [f32; 4] {
    let [x, y, ..] = panel(screen);
    [
        x + PADDING + (place % 2) as f32 * (COLUMN + GAP),
        y + 48.0 + (place / 2) as f32 * ROW,
        COLUMN,
        20.0,
    ]
}

fn footer(screen: [f32; 2], place: usize) -> [f32; 4] {
    let [x, y, _, h] = panel(screen);
    [
        x + PADDING + place as f32 * (COLUMN + GAP),
        y + h - PADDING - 20.0,
        COLUMN,
        20.0,
    ]
}

/// The controls of `tab` with where they are.
fn controls(screen: [f32; 2], tab: usize) -> impl Iterator<Item = (usize, [f32; 4])> {
    OPTIONS
        .iter()
        .enumerate()
        .filter(move |(_, option)| option.tab == tab)
        .enumerate()
        .map(move |(place, (index, _))| (index, cell(screen, place)))
}

pub fn hit(menu: &Menu, at: [f32; 2]) -> Target {
    let screen = menu.screen;
    if let Some(tab) = (0..TABS.len()).find(|&tab| contains(tab_rect(screen, tab), at)) {
        Target::Tab(tab)
    } else if let Some((index, _)) = controls(screen, menu.tab).find(|(_, r)| contains(*r, at)) {
        Target::Option(index)
    } else if contains(footer(screen, 0), at) {
        Target::Reset
    } else if contains(footer(screen, 1), at) {
        Target::Done
    } else {
        Target::Nothing
    }
}

/// Moves a slider to where the pointer is.
pub fn drag(menu: &Menu, values: &mut Values, index: usize, x: f32) {
    let Kind::Range { min, max, step, .. } = OPTIONS[index].kind else {
        return;
    };
    let Some((_, rect)) = controls(menu.screen, menu.tab).find(|(i, _)| *i == index) else {
        return;
    };
    let share = ((x - rect[0] - HANDLE / 2.0) / (rect[2] - HANDLE)).clamp(0.0, 1.0);
    values.0[index] = crate::settings::snap(min + f64::from(share) * (max - min), min, max, step);
}

fn word(host: &dyn ClientHost, key: &str, english: &str) -> String {
    host.translate(key).unwrap_or_else(|| english.to_string())
}

/// What a control reads: the option's name and value.
fn label(host: &dyn ClientHost, values: &Values, index: usize) -> String {
    let option = OPTIONS[index];
    let name = word(
        host,
        &format!("pickupnotifier_port.setting.{}", option.key),
        option.key,
    );
    let value = values.0[index];
    let shown = match option.kind {
        Kind::Toggle(_) if value != 0.0 => word(host, "options.on", "ON"),
        Kind::Toggle(_) => word(host, "options.off", "OFF"),
        Kind::Choice(names, _) => {
            let choice = names[value as usize];
            word(
                host,
                &format!("pickupnotifier_port.option.{}.{choice}", option.key),
                choice,
            )
        }
        Kind::Color(_) => {
            let color = COLORS[value as usize].0;
            word(host, &format!("pickupnotifier_port.color.{color}"), color)
        }
        // Times are kept in ticks and read in seconds.
        Kind::Range { .. } if option.key.ends_with("_time") => format!(
            "{} {}",
            value / 20.0,
            word(host, "pickupnotifier_port.unit.seconds", "s")
        ),
        Kind::Range { .. } if option.key == "max_height" => {
            format!("{}%", (value * 100.0).round())
        }
        Kind::Range { .. } => value.to_string(),
    };
    format!("{name}: {shown}")
}

fn centred(draw: &mut dyn DrawContext, text: &str, rect: [f32; 4], color: u32) {
    let width = draw.text_width(text);
    let at = [
        (rect[0] + (rect[2] - width) / 2.0).floor(),
        (rect[1] + (rect[3] - 8.0) / 2.0).floor(),
    ];
    draw.text(text, at, color, true);
}

fn button(draw: &mut dyn DrawContext, rect: [f32; 4], label: String, mouse: [f32; 2]) {
    // A plain label can't be too deep to draw.
    let _ = draw.widget_button(rect, &Text::literal(label), true, contains(rect, mouse));
}

fn slider(draw: &mut dyn DrawContext, rect: [f32; 4], share: f32, label: &str, highlighted: bool) {
    draw.gui_nine_slice("gui/sprites/widget/slider", rect, 0xFFFF_FFFF);
    let handle = if highlighted {
        "gui/sprites/widget/slider_handle_highlighted"
    } else {
        "gui/sprites/widget/slider_handle"
    };
    let x = (rect[0] + share * (rect[2] - HANDLE)).floor();
    draw.gui_nine_slice(handle, [x, rect[1], HANDLE, rect[3]], 0xFFFF_FFFF);
    centred(draw, label, rect, 0xFFFF_FFFF);
}

/// Splits a description into lines a tooltip can show.
fn wrap(draw: &dyn DrawContext, text: &str) -> Vec<Text> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for next in text.split_whitespace() {
        let longer = if line.is_empty() {
            next.to_string()
        } else {
            format!("{line} {next}")
        };
        if draw.text_width(&longer) > TOOLTIP_WIDTH && !line.is_empty() {
            lines.push(Text::literal(std::mem::replace(
                &mut line,
                next.to_string(),
            )));
        } else {
            line = longer;
        }
    }
    if !line.is_empty() {
        lines.push(Text::literal(line));
    }
    lines
}

pub fn draw(
    draw: &mut dyn DrawContext,
    host: &dyn ClientHost,
    menu: &Menu,
    values: &Values,
    mouse: [f32; 2],
) {
    let screen = menu.screen;
    let [x, y, w, h] = panel(screen);
    // The page underneath stays dimmed out; its pointer doesn't reach the window.
    let pointer = if menu.palette { [-1.0, -1.0] } else { mouse };
    draw.fill([0.0, 0.0, screen[0], screen[1]], 0xE000_0000);
    draw.fill([x - 2.0, y - 2.0, w + 4.0, h + 4.0], 0xFF00_0000);
    draw.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], 0xFFA0_A0A0);
    draw.fill([x, y, w, h], 0xFF20_2020);
    let title = word(host, "pickupnotifier_port.menu.title", "Pick Up Notifier");
    centred(draw, &title, [x, y + 4.0, w, 12.0], 0xFFFF_FFFF);

    for (tab, name) in TABS.iter().enumerate() {
        let rect = tab_rect(screen, tab);
        let sprite = match (tab == menu.tab, contains(rect, pointer)) {
            (true, true) => "gui/sprites/widget/tab_selected_highlighted",
            (true, false) => "gui/sprites/widget/tab_selected",
            (false, true) => "gui/sprites/widget/tab_highlighted",
            (false, false) => "gui/sprites/widget/tab",
        };
        draw.gui_nine_slice(sprite, rect, 0xFFFF_FFFF);
        let label = word(host, &format!("pickupnotifier_port.tab.{name}"), name);
        let color = if tab == menu.tab {
            0xFFFF_FFFF
        } else {
            0xFFA0_A0A0
        };
        centred(draw, &label, rect, color);
    }

    let mut hovered = None;
    for (index, rect) in controls(screen, menu.tab) {
        let text = label(host, values, index);
        let over = contains(rect, pointer);
        if over {
            hovered = Some(index);
        }
        match OPTIONS[index].kind {
            Kind::Range { min, max, .. } => {
                let share = ((values.0[index] - min) / (max - min)) as f32;
                let held = over || menu.dragging == Some(index);
                slider(draw, rect, share, &text, held);
            }
            _ => button(draw, rect, text, pointer),
        }
    }

    let reset = word(host, "pickupnotifier_port.menu.reset", "Reset all");
    button(draw, footer(screen, 0), reset, pointer);
    button(
        draw,
        footer(screen, 1),
        word(host, "gui.done", "Done"),
        pointer,
    );

    if let Some(index) = hovered.filter(|_| menu.dragging.is_none()) {
        let key = format!("pickupnotifier_port.setting.{}.tooltip", OPTIONS[index].key);
        if let Some(description) = host.translate(&key) {
            let lines = wrap(draw, &description);
            let _ = draw.gui_tooltip(&lines, pointer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(tab: usize) -> Menu {
        Menu {
            tab,
            screen: [427.0, 240.0],
            ..Menu::default()
        }
    }

    fn middle(rect: [f32; 4]) -> [f32; 2] {
        [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0]
    }

    #[test]
    fn tabs_controls_and_footer_can_be_clicked() {
        for tab in 0..TABS.len() {
            let menu = menu(tab);
            assert_eq!(
                hit(&menu, middle(tab_rect(menu.screen, tab))),
                Target::Tab(tab)
            );
            for (index, rect) in controls(menu.screen, tab) {
                assert_eq!(hit(&menu, middle(rect)), Target::Option(index));
                // No control runs into the footer.
                assert!(rect[1] + rect[3] <= footer(menu.screen, 0)[1]);
            }
            assert_eq!(hit(&menu, middle(footer(menu.screen, 0))), Target::Reset);
            assert_eq!(hit(&menu, middle(footer(menu.screen, 1))), Target::Done);
            assert_eq!(hit(&menu, [1.0, 1.0]), Target::Nothing);
        }
    }

    #[test]
    fn dragging_reaches_both_ends_of_a_slider() {
        let menu = menu(3);
        let (index, rect) = controls(menu.screen, 3)
            .find(|(i, _)| OPTIONS[*i].key == "offset_x")
            .unwrap();
        let mut values = Values::default();
        drag(&menu, &mut values, index, rect[0] - 50.0);
        assert_eq!(values.get("offset_x"), 0.0);
        drag(&menu, &mut values, index, rect[0] + rect[2] + 50.0);
        assert_eq!(values.get("offset_x"), 200.0);
    }
}
