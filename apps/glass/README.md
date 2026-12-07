# vchudaev Dashboard, Glass edition

A second face for the dashboard: the same Rust core, drawn as liquid glass.
Rust + Bevy + a WGSL shader for the glass, Rune for the look, layout and motion.

## Run

```bash
cd apps/glass
CARGO_TARGET_DIR=../../target cargo run --release
```

Bundle: `scripts/build_app.sh` writes `build/vchudaev Dashboard Glass.app`.

## How it is built

- **Core**: `src/main.rs` includes the main app's modules (`db`, `model`, `site`,
  `shell`, `mcp`, `ai`, `analytics`, `keychain`) by path. No logic is copied and
  nothing in the main app is changed.
- **Glass**: `src/glass.rs` + `src/glass.wgsl`. One fullscreen material draws the
  moving backdrop and up to 64 glass panes: rounded-rect SDF, lens refraction at
  the bezel, frost blur, chromatic split, rim light, sheen, shadow, pointer glow.
- **UI**: egui draws text and controls on top (`src/ui.rs`, `src/screens/*`).
  Each widget registers its pane with the glass layer every frame.
- **Rune**: `scripts/glass.rn` decides the navigation, the theme of each section,
  the layout numbers, springs, hover and press response, toasts and greetings.
  It also builds the whole Overview screen from app data (`overview`: structs with
  methods, an enum of panel items, closures and iterators) and runs the scene
  (`scene`: a generator hands out soap bubbles, the colour clouds turn with time).
  Rust only draws what the script describes.
  The app reloads the file when it changes. A broken file falls back to the
  built-in copy; a function that fails at run time shows its error on the screen.

## Keys

- `Cmd+1` … `Cmd+7`: sections
- `Cmd+R`: reload data

## Debug

- `GLASS_SNAPSHOT=<dir>`: write one PNG per section and quit (the screen must be unlocked and awake)
- `GLASS_SECTION=<name>`: start on, or snapshot only, one section
- `GLASS_SNAPSHOT_OPEN=1`: snapshot with the editor panels open
- `GLASS_APPEARANCE=light|dark`: force the appearance

## Safety

Publishing happens only after a click and a second confirming click.
Private fact cards are never written to public targets; that rule lives in the core.
