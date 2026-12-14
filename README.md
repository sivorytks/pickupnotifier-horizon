# Pick Up Notifier (unofficial port) for Horizon

Shows what you have just picked up: items, arrows and experience, in a list at the edge of the screen.

A port of [Pick Up Notifier](https://modrinth.com/mod/pick-up-notifier) by Fuzs
([source](https://github.com/Fuzss/pickupnotifier), branch `26.3.x`, MPL-2.0), started with
[Hopper](https://usehopper.dev). Not affiliated with Pick Up Notifier or its author.

## What it does

- A row for each pickup, with the icon, name (in its rarity colour) and amount.
- Repeated pickups merge into one row. Old rows slide out and fade.
- Its own settings window with four tabs (what to show, the row, timing, position), sliders,
  descriptions and "Reset all": Options > Mods > Pick Up Notifier > Config > Settings. Text colour
  is picked from the sixteen chat colours. The window needs a mouse (Esc closes it); the settings
  are also plain lines in `config/pickupnotifier_port.txt`.
- Items to never show: one id (`minecraft:dirt`) or whole mod (`somemod:*`) per line in
  `config/pickupnotifier_port-hidden.txt`. The file is created on first run and re-read every 5 seconds.
- English and Russian.

## Where pickups come from

| Where you play | Items | Arrows and experience |
| --- | --- | --- |
| Singleplayer, a LAN world whose host has the mod, a server with the mod | exact | shown |
| Any other server | guessed (optional setting) | not shown |

Guessing counts whatever your inventory gains while no screen is open. It is **inexact**: `/give`,
swapping an item back from the off hand or unequipping armour by right click count as pickups too.
Turn it off with "Guess on other servers".

## Differences from the original

- Item icons don't fade (Horizon gives mods no way to draw a see-through item), and a newly
  picked icon bounces by growing instead of squashing.
- Four screen corners instead of nine positions.
- The hidden items list is a file, not a config screen entry, and takes no item tags.
- No backpack integration and no separate server settings.

## Worlds

Horizon treats every sandboxed mod as a content mod: if you remove this mod and open a world you
played with it, the game warns about "missing mods". This mod adds no blocks or items, so there is
nothing to lose.

## Tested

On Horizon Dec 6 (11cd443), singleplayer, in a separate game folder: items, renamed and enchanted
items, rarity colours, merging, partial pickups, arrows, experience, sliding and fading, settings,
hidden items, Russian, and the settings window (tabs, buttons, sliders by drag and wheel,
colours, reset, the saved file). Guessing was tested in singleplayer with exact reports switched off in a
throwaway build.

Not tested: a LAN guest, a dedicated server with or without the mod, other mods' items, a
controller, Linux and macOS.

Frame rate on a Radeon 760M at 1280x720, 10 second runs: 892-896 FPS without the mod, 884-889 with
the mod and an empty list, 858-867 with 18 rows on screen.

## Building

```
cargo horizon-mod build --wasm
```

writes `target/horizon-mod/pickupnotifier_port.hmod`. Unit tests: `cargo test`.

## License

MPL-2.0, as the original: see [LICENSE](LICENSE). The code is a rewrite in Rust of the original's
client logic. The icon and translations are new; none of the original's assets are included.
