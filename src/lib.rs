//! Pick Up Notifier (unofficial port): a port of Pick Up Notifier by Fuzs
//! (https://github.com/Fuzss/pickupnotifier, MPL-2.0) to Horizon.
//!
//! The world's side (singleplayer, a LAN host or a server with the mod) reports each pickup
//! to the player on a channel of its own; the player's side keeps the list and draws it.
//! On a server without the mod, pickups are guessed from the inventory (see `guess`).

mod draw;
mod guess;
mod log;
mod menu;
mod message;
mod palette;
mod settings;

use crate::guess::Guess;
use crate::log::{Entry, Kind, Log};
use crate::menu::{Menu, Target};
use crate::message::{Message, Stack};
use crate::palette::{COLORS, Hit, Labels};
use crate::settings::{Combine, Config, Kind as SettingKind, OPTIONS, Values};
use mod_api::{
    self, ClientHost, ClientPlayerCloneEvent, ClientPlayerLoggingOutEvent, ClientTickPostEvent,
    ConfigPath, DrawContext, Flow, GuiLayer, GuiLayerDrawEvent, GuiLayerPlacement, Hooks,
    IPayloadContext, IPayloadHandler, Identifier, ItemPickedUpPartialEvent, ItemPickedUpPostEvent,
    ItemRarity, ItemResource, ItemStack, PayloadBytes, PayloadHandleError, PayloadId,
    PickupXpEvent, PlayerLoggedInEvent, PlayerPickupArrowEvent, RegisterGuiLayersEvent, Registrar,
    RegistrationContext, ScreenClosingEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, ServerHost,
    SettingChangedEvent, SettingSpec, SoundPlay,
};
use std::sync::{Arc, Mutex, MutexGuard};

pub const ID: &str = "pickupnotifier_port";
const LAYER: &str = "pickupnotifier_port:pick_up_entries";
/// Items the list never shows, one id (or `namespace:*`) a line, in the game's `config/`.
const HIDDEN_FILE: &str = "pickupnotifier_port-hidden.txt";
const HIDDEN_TEMPLATE: &str = "\
# Items Pick Up Notifier never shows, one per line.
# An item id (minecraft:cobblestone) or a whole mod (somemod:*).
";
/// Ticks between two reads of the hidden items file.
const HIDDEN_RELOAD: u32 = 100;
/// The one row on the mod's page in Options > Mods: a button that opens the settings window.
const OPEN_MENU: &str = "open_menu";

/// Messages from the world's side, waiting for the next client tick.
static INBOX: Mutex<Vec<Message>> = Mutex::new(Vec::new());
static STATE: Mutex<Option<State>> = Mutex::new(None);

#[derive(Default)]
struct State {
    config: Config,
    log: Log,
    guess: Guess,
    server_reports: bool,
    hidden: Vec<String>,
    hidden_read: bool,
    ticks: u32,
    /// Ticks passed since the last client tick, for smooth movement between ticks.
    partial: f32,
    gui_height: f32,
    background_opacity: f32,
    values: Values,
    values_read: bool,
    /// The settings window, while open.
    menu: Option<Menu>,
}

fn state() -> MutexGuard<'static, Option<State>> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn inbox() -> MutexGuard<'static, Vec<Message>> {
    INBOX
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct Receive;

impl IPayloadHandler for Receive {
    fn handle(
        &self,
        payload: PayloadBytes,
        _context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        // A body from another version of the mod is dropped, not a reason to disconnect.
        if let Some(message) = Message::decode(&payload.0) {
            inbox().push(message);
        }
        Ok(())
    }
}

fn send(host: &mut dyn ServerHost, player: u128, message: &Message) {
    if let Some(player) = host.player(player) {
        // A player without the mod refuses the optional channel, which is fine.
        let _ = player.send_payload(
            host,
            &PayloadId(message::CHANNEL.into()),
            PayloadBytes(message.encode()),
        );
    }
}

fn send_item(host: &mut dyn ServerHost, player: u128, stack: &ItemStack, count: u32, arrow: bool) {
    if count == 0 {
        return;
    }
    let id = stack.item().id(host);
    let message = Message::Item {
        stack: Stack::of(stack, id, count),
        arrow,
    };
    send(host, player, &message);
}

fn rebuild(host: &dyn ClientHost, stack: &Stack) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(&stack.id).ok()?)?;
    let mut built = ItemStack::new(key, stack.count)?;
    if let Some(damage) = stack.damage {
        built.set_damage(damage);
    }
    if let Some(components) = &stack.components {
        built.set_components(components.as_nbt().clone()).ok()?;
    }
    Some(built)
}

/// Whether `hidden` names the item `id` or its whole namespace.
fn is_hidden(hidden: &[String], id: &str) -> bool {
    let namespace = id.split(':').next().unwrap_or_default();
    hidden
        .iter()
        .any(|line| line == id || line.strip_suffix(":*") == Some(namespace))
}

fn parse_hidden(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            if line.contains(':') {
                line.to_string()
            } else {
                format!("minecraft:{line}")
            }
        })
        .collect()
}

fn read_hidden(host: &dyn ClientHost) -> Vec<String> {
    let Ok(path) = ConfigPath::new(HIDDEN_FILE) else {
        return Vec::new();
    };
    let files = host.config_files();
    match files.read(&path) {
        Ok(bytes) => parse_hidden(&String::from_utf8_lossy(&bytes)),
        Err(_) => {
            // Leave a file behind that says what it is for; an existing one stays.
            if matches!(files.stat(&path), Ok(None)) {
                let _ = files.write(&path, HIDDEN_TEMPLATE.as_bytes());
            }
            Vec::new()
        }
    }
}

/// The entry an item makes, or nothing for a hidden one.
fn item_entry(host: &dyn ClientHost, state: &State, stack: ItemStack) -> Option<Entry> {
    if is_hidden(&state.hidden, &stack.item().id(host)) {
        return None;
    }
    let mut named = stack.clone();
    // When every name is merged, the row carries the item's own name, not one player's.
    if state.config.combine == Combine::Always
        && let Some(components) = stack.components()
    {
        let mut patch = components.as_nbt().clone();
        patch.retain(|key, _| key.to_string_lossy() != "minecraft:custom_name");
        let _ = named.set_components(patch);
    }
    let resource = ItemResource::of(&stack);
    let mut entry = Entry::new(
        Kind::Item(stack.clone()),
        host.hover_name(&named),
        stack.count(),
    );
    entry.rarity = resource.rarity(host);
    entry.enchanted = resource.foil(host);
    Some(entry)
}

fn experience_entry(host: &dyn ClientHost, config: &Config, value: u32) -> Entry {
    let name = host
        .translate("entity.minecraft.experience_orb")
        .unwrap_or_else(|| "Experience Orb".into());
    let amount = if config.experience_value { value } else { 1 };
    let mut entry = Entry::new(Kind::Experience, name, amount);
    entry.rarity = ItemRarity::Uncommon;
    entry
}

/// The settings file, or nothing when there is none yet.
fn read_values(host: &dyn ClientHost) -> Option<Values> {
    let path = ConfigPath::new(settings::FILE).ok()?;
    let bytes = host.config_files().read(&path).ok()?;
    Some(Values::parse(&String::from_utf8_lossy(&bytes)))
}

fn click(host: &dyn ClientHost) {
    host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
}

fn labels(host: &dyn ClientHost) -> Labels {
    let word =
        |key: &str, english: &str| host.translate(key).unwrap_or_else(|| english.to_string());
    Labels {
        title: word("pickupnotifier_port.setting.text_color", "Text color"),
        done: word("gui.done", "Done"),
        names: COLORS.map(|(name, _)| word(&format!("pickupnotifier_port.color.{name}"), name)),
        sample: word("pickupnotifier_port.palette.sample", "1x Golden Apple"),
    }
}

impl State {
    /// Reads the settings file; edits made to it by hand are picked up too.
    fn load(&mut self, host: &dyn ClientHost) {
        self.values_read = true;
        self.values = read_values(host).unwrap_or_default();
        self.config = self.values.config();
    }

    fn save(&mut self, host: &dyn ClientHost) {
        self.config = self.values.config();
        if let Ok(path) = ConfigPath::new(settings::FILE) {
            // A failed write keeps the choice for this session.
            let _ = host
                .config_files()
                .write(&path, self.values.serialize().as_bytes());
        }
    }

    fn close_menu(&mut self, host: &dyn ClientHost) {
        self.menu = None;
        self.save(host);
    }

    /// A left or right press on the settings window.
    fn press(&mut self, host: &dyn ClientHost, mut menu: Menu, mouse: [f32; 2], back: bool) {
        if menu.palette {
            match palette::hit(menu.screen, mouse) {
                Hit::Color(color) => {
                    if let Some(index) = OPTIONS.iter().position(|o| o.key == "text_color") {
                        self.values.0[index] = color as f64;
                        click(host);
                        self.save(host);
                    }
                }
                Hit::Done | Hit::Outside => {
                    menu.palette = false;
                    click(host);
                }
                Hit::Panel => {}
            }
            self.menu = Some(menu);
            return;
        }
        match menu::hit(&menu, mouse) {
            Target::Tab(tab) => {
                menu.tab = tab;
                click(host);
            }
            Target::Option(index) => match OPTIONS[index].kind {
                SettingKind::Range { .. } => {
                    menu.dragging = Some(index);
                    menu::drag(&menu, &mut self.values, index, mouse[0]);
                    self.config = self.values.config();
                }
                SettingKind::Color(_) => {
                    menu.palette = true;
                    click(host);
                }
                _ => {
                    self.values.step(index, back);
                    click(host);
                    self.save(host);
                }
            },
            Target::Reset => {
                self.values = Values::default();
                click(host);
                self.save(host);
            }
            Target::Done => {
                click(host);
                self.close_menu(host);
                return;
            }
            Target::Nothing => {}
        }
        self.menu = Some(menu);
    }

    fn add(&mut self, entry: Entry) {
        let height = if self.gui_height > 0.0 {
            self.gui_height
        } else {
            240.0
        };
        let capacity = log::capacity(height, &self.config);
        self.log.add(entry, &self.config, capacity);
    }

    fn tick(&mut self, host: &mut dyn ClientHost) {
        self.partial = 0.0;
        self.ticks = self.ticks.wrapping_add(1);
        let messages = std::mem::take(&mut *inbox());
        let Some(player) = host.local_player() else {
            self.log.entries.clear();
            return;
        };
        if !self.values_read || self.menu.is_none() && self.ticks % HIDDEN_RELOAD == 0 {
            self.load(host);
        }
        self.background_opacity = host.gui_options().text_background_opacity;
        if !self.hidden_read || self.ticks % HIDDEN_RELOAD == 0 {
            self.hidden_read = true;
            self.hidden = read_hidden(host);
        }
        let creative = player.is_creative(host) == Some(true);
        let muted = creative && self.config.disable_in_creative;

        for message in messages {
            let entry = match message {
                Message::Hello => {
                    self.server_reports = true;
                    None
                }
                _ if muted => None,
                Message::Item { stack, arrow } => {
                    let wanted = if arrow {
                        self.config.include_arrows
                    } else {
                        self.config.include_items
                    };
                    rebuild(host, &stack)
                        .filter(|_| wanted)
                        .and_then(|stack| item_entry(host, self, stack))
                }
                Message::Experience { value } => (self.config.include_experience && value > 0)
                    .then(|| experience_entry(host, &self.config, value)),
            };
            if let Some(entry) = entry {
                self.add(entry);
            }
        }

        let inventory = player.inventory(host).unwrap_or_default();
        if !self.server_reports && self.config.guess_pickups {
            let busy = host.current_screen().is_some();
            // Creative gains are block picking and the creative inventory, not pickups.
            for gain in self.guess.tick(inventory.clone(), busy || creative) {
                if self.config.include_items
                    && let Some(entry) = item_entry(host, self, gain)
                {
                    self.add(entry);
                }
            }
        }

        if !host.is_paused() {
            self.log.tick(&self.config);
        }
        if self.config.inventory_count {
            for entry in &mut self.log.entries {
                if let Kind::Item(mine) = &entry.kind {
                    entry.in_inventory = inventory
                        .iter()
                        .filter(|stack| stack.same_item(mine))
                        .map(ItemStack::count)
                        .sum();
                }
            }
        }
    }
}

#[derive(Default)]
struct PickUpNotifier;

#[mod_api::horizon_mod]
impl Hooks for PickUpNotifier {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // Two options that read the same: every press changes the value, which opens the window.
        let open = ["pickupnotifier_port.option.open_menu"; 2];
        let _ = r.register_setting(SettingSpec::choice(
            OPEN_MENU,
            "pickupnotifier_port.setting.open_menu",
            open,
            0,
        ));
        r.payload_handlers()
            .registrar("1")
            .optional()
            .play_to_client(PayloadId(message::CHANNEL.into()), Some(Arc::new(Receive)));
    }

    fn register_gui_layers(
        &self,
        _context: &RegistrationContext,
        event: &mut RegisterGuiLayersEvent<'_>,
    ) {
        event.layers.push(GuiLayer {
            id: LAYER.into(),
            placement: GuiLayerPlacement::Above("minecraft:effects".into()),
        });
    }

    fn gui_layer_draw(&self, _host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != LAYER {
            return;
        }
        let draw: &mut dyn DrawContext = &mut *event.draw;
        let mut state = state();
        let state = state.get_or_insert_with(State::default);
        state.gui_height = draw.size()[1];
        state.partial = (state.partial + draw.game_time_delta_ticks()).min(1.0);
        if !state.log.entries.is_empty() {
            draw::list(
                draw,
                &state.log,
                &state.config,
                state.partial,
                state.background_opacity,
            );
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        state().get_or_insert_with(State::default).tick(host);
    }

    fn client_player_logging_out(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingOutEvent,
    ) {
        inbox().clear();
        if let Some(state) = state().as_mut() {
            state.log.entries.clear();
            state.guess.reset();
            state.server_reports = false;
        }
    }

    fn client_player_clone(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerCloneEvent) {
        if let Some(state) = state().as_mut() {
            state.log.entries.clear();
            state.guess.reset();
        }
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut SettingChangedEvent<'_>) {
        if event.key != OPEN_MENU {
            return;
        }
        let mut state = state();
        let state = state.get_or_insert_with(State::default);
        state.load(host);
        state.menu = Some(Menu::default());
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let mut state = state();
        let Some(state) = state.as_mut() else { return };
        let Some(mut menu) = state.menu else { return };
        if !menu.over.is_empty() && menu.over != event.screen.id {
            state.close_menu(host);
            return;
        }
        menu.over = event.screen.id;
        menu.screen = event.draw.size();
        state.menu = Some(menu);
        let draw: &mut dyn DrawContext = &mut *event.draw;
        menu::draw(draw, host, &menu, &state.values, event.screen.mouse);
        if menu.palette {
            let selected = state.values.get("text_color") as usize;
            palette::draw(draw, event.screen.mouse, selected, &labels(host));
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        let mut state = state();
        let Some(state) = state.as_mut() else {
            return Flow::Continue;
        };
        let Some(menu) = state.menu else {
            return Flow::Continue;
        };
        // Left goes forward, right goes back, as vanilla's cycle buttons do with Shift.
        if event.button == 0 || event.button == 1 {
            let back = event.button == 1 || event.modifiers & 1 != 0;
            state.press(host, menu, event.screen.mouse, back);
        }
        // Nothing under the window is clicked through it.
        Flow::Cancel
    }

    fn screen_mouse_dragged_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        let mut state = state();
        let Some(state) = state.as_mut() else {
            return Flow::Continue;
        };
        let Some(menu) = state.menu else {
            return Flow::Continue;
        };
        if let Some(index) = menu.dragging {
            menu::drag(&menu, &mut state.values, index, event.screen.mouse[0]);
            state.config = state.values.config();
        }
        Flow::Cancel
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        _event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        let mut state = state();
        let Some(state) = state.as_mut() else {
            return Flow::Continue;
        };
        let Some(menu) = state.menu.as_mut() else {
            return Flow::Continue;
        };
        if menu.dragging.take().is_some() {
            click(host);
            state.save(host);
        }
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        let mut state = state();
        let Some(state) = state.as_mut() else {
            return Flow::Continue;
        };
        let Some(menu) = state.menu else {
            return Flow::Continue;
        };
        // The wheel nudges the slider under the pointer by one step.
        if !menu.palette
            && let Target::Option(index) = menu::hit(&menu, event.screen.mouse)
            && matches!(OPTIONS[index].kind, SettingKind::Range { .. })
            && event.scroll[1] != 0.0
        {
            state.values.step(index, event.scroll[1] < 0.0);
            state.save(host);
        }
        Flow::Cancel
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        let mut state = state();
        let Some(state) = state.as_mut() else {
            return Flow::Continue;
        };
        let Some(menu) = state.menu.as_mut() else {
            return Flow::Continue;
        };
        if event.key.ends_with("escape") || event.key.ends_with("enter") {
            if menu.palette {
                menu.palette = false;
            } else {
                state.close_menu(host);
            }
        }
        Flow::Cancel
    }

    fn screen_closing(&self, host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        if let Some(state) = state().as_mut()
            && state.menu.is_some()
        {
            state.close_menu(host);
        }
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        send(host, event.player, &Message::Hello);
    }

    fn item_picked_up_post(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ItemPickedUpPostEvent<'_>,
    ) {
        let left = event.remaining.as_ref().map_or(0, ItemStack::count);
        let taken = event.original.count().saturating_sub(left);
        send_item(host, event.player, event.original, taken, false);
    }

    fn item_picked_up_partial(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ItemPickedUpPartialEvent<'_>,
    ) {
        let left = event.remaining.as_ref().map_or(0, ItemStack::count);
        let taken = event.original.count().saturating_sub(left);
        send_item(host, event.player, event.original, taken, false);
    }

    fn player_pickup_arrow(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerPickupArrowEvent<'_>,
    ) {
        let stack = Identifier::parse(event.item)
            .ok()
            .and_then(|id| host.item_key(&id))
            .map(ItemStack::of);
        if let Some(stack) = stack {
            send_item(host, event.player, &stack, 1, true);
        }
    }

    fn pickup_xp(&self, host: &mut dyn ServerHost, event: &mut PickupXpEvent<'_>) -> Flow {
        let value = u32::try_from(event.value).unwrap_or(0);
        send(host, event.player, &Message::Experience { value });
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_items_file() {
        let hidden = parse_hidden("# note\n\n cobblestone \nsomemod:*\nother:thing\n");
        assert!(is_hidden(&hidden, "minecraft:cobblestone"));
        assert!(is_hidden(&hidden, "somemod:anything"));
        assert!(is_hidden(&hidden, "other:thing"));
        assert!(!is_hidden(&hidden, "minecraft:stone"));
        assert!(!is_hidden(&hidden, "other:else"));
    }
}
