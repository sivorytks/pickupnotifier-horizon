//! Pick Up Notifier (unofficial port): a port of Pick Up Notifier by Fuzs
//! (https://github.com/Fuzss/pickupnotifier, MPL-2.0) to Horizon.
//!
//! The world's side (singleplayer, a LAN host or a server with the mod) reports each pickup
//! to the player on a channel of its own; the player's side keeps the list and draws it.
//! On a server without the mod, pickups are guessed from the inventory (see `guess`).

mod draw;
mod guess;
mod log;
mod message;
mod palette;
mod settings;

use crate::guess::Guess;
use crate::log::{Entry, Kind, Log};
use crate::message::{Message, Stack};
use crate::palette::{COLORS, Hit, Labels};
use crate::settings::{Combine, Config, TEXT_COLOR};
use mod_api::{
    self, ClientHost, ClientPlayerCloneEvent, ClientPlayerLoggingOutEvent, ClientTickPostEvent,
    ConfigPath, DrawContext, Flow, GuiLayer, GuiLayerDrawEvent, GuiLayerPlacement, Hooks,
    IPayloadContext, IPayloadHandler, Identifier, ItemPickedUpPartialEvent, ItemPickedUpPostEvent,
    ItemRarity, ItemResource, ItemStack, PayloadBytes, PayloadHandleError, PayloadId,
    PickupXpEvent, PlayerLoggedInEvent, PlayerPickupArrowEvent, RegisterGuiLayersEvent, Registrar,
    RegistrationContext, ScreenClosingEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
    ServerHost, SettingChangedEvent,
};
use std::sync::{Arc, Mutex, MutexGuard};

pub const ID: &str = "pickupnotifier";
const LAYER: &str = "pickupnotifier:pick_up_entries";
/// Items the list never shows, one id (or `namespace:*`) a line, in the game's `config/`.
const HIDDEN_FILE: &str = "pickupnotifier-hidden.txt";
const HIDDEN_TEMPLATE: &str = "\
# Items Pick Up Notifier never shows, one per line.
# An item id (minecraft:cobblestone) or a whole mod (somemod:*).
";
/// Ticks between two reads of the hidden items file.
const HIDDEN_RELOAD: u32 = 100;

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
    /// The chosen text colour, once read.
    color: Option<usize>,
    /// The screen the colour window is open over.
    palette: Option<&'static str>,
    /// The GUI size the window was last drawn at.
    palette_screen: [f32; 2],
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

/// Takes `index` as the text colour, for good.
fn choose(host: &dyn ClientHost, state: &mut State, index: usize) {
    state.color = Some(index);
    state.config.text_color = COLORS[index].1;
    host.set_setting(ID, TEXT_COLOR, &index.to_string());
}

fn labels(host: &dyn ClientHost) -> Labels {
    let word =
        |key: &str, english: &str| host.translate(key).unwrap_or_else(|| english.to_string());
    Labels {
        title: word("pickupnotifier.setting.text_color", "Text color"),
        done: word("gui.done", "Done"),
        names: COLORS.map(|(name, _)| word(&format!("pickupnotifier.color.{name}"), name)),
        sample: word("pickupnotifier.palette.sample", "1x Golden Apple"),
    }
}

impl State {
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
        self.config = settings::read(host);
        self.color = Some(settings::text_color_index(host));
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
        settings::register(r);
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
        if event.key != TEXT_COLOR {
            return;
        }
        let mut state = state();
        let state = state.get_or_insert_with(State::default);
        // The button stepped the value on; put the player's colour back and ask for a new one.
        let stepped = settings::text_color_index(host);
        let previous = state
            .color
            .unwrap_or((stepped + COLORS.len() - 1) % COLORS.len());
        choose(host, state, previous);
        state.palette = host.current_screen().map(|_| "");
        state.palette_screen = [0.0, 0.0];
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let mut state = state();
        let Some(state) = state.as_mut() else { return };
        let Some(over) = state.palette else { return };
        if !over.is_empty() && over != event.screen.id {
            state.palette = None;
            return;
        }
        state.palette = Some(event.screen.id);
        state.palette_screen = event.draw.size();
        let selected = state.color.unwrap_or(palette::WHITE);
        palette::draw(
            &mut *event.draw,
            event.screen.mouse,
            selected,
            &labels(host),
        );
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
        if state.palette.is_none() {
            return Flow::Continue;
        }
        if event.button == 0 {
            match palette::hit(state.palette_screen, event.screen.mouse) {
                Hit::Color(index) => choose(host, state, index),
                Hit::Done | Hit::Outside => state.palette = None,
                Hit::Panel => {}
            }
        }
        // Nothing under the window is clicked through it.
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(
        &self,
        _host: &dyn ClientHost,
        _event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        match state().as_ref() {
            Some(state) if state.palette.is_some() => Flow::Cancel,
            _ => Flow::Continue,
        }
    }

    fn screen_key_pressed_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        let mut state = state();
        let Some(state) = state.as_mut() else {
            return Flow::Continue;
        };
        if state.palette.is_none() {
            return Flow::Continue;
        }
        if event.key.ends_with("escape") || event.key.ends_with("enter") {
            state.palette = None;
        }
        Flow::Cancel
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        if let Some(state) = state().as_mut() {
            state.palette = None;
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
