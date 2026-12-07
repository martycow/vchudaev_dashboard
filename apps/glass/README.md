# vchudaev Dashboard, Glass edition

A second face for the dashboard: the same Rust core, drawn as liquid glass.
Rust + Bevy + a WGSL shader for the glass, Rune for the look, layout and motion.

## Run

```bash
cd apps/glass
CARGO_TARGET_DIR=../../target cargo run --release
```

Bundle: `scripts/build_app.sh` writes `build.nosync/vchudaev Dashboard Glass.app`.

## How it is built

- **Core**: `src/main.rs` includes the main app's modules (`db`, `model`, `site`,
  `shell`, `mcp`, `ai`, `analytics`, `keychain`) by path. No logic is copied and
  nothing in the main app is changed.
- **Glass**: `src/glass.rs` + `src/glass.wgsl`. One fullscreen material draws the
  moving backdrop and up to 64 glass panes: rounded-rect SDF, lens refraction at
  the bezel, frost blur, chromatic split, rim light, sheen, shadow, pointer glow.
- **Rune**: `scripts/glass.rn` is the interface. It decides the navigation, the theme
  of each section, where every panel sits, the springs and the scene (soap bubbles
  from a generator, colour clouds that turn with time), and it builds all seven
  screens and Settings: each `screen_*` function gets the app's data and returns a tree of
  panels, rows, fields and buttons. The comment block "Building blocks of a
  screen" in the script lists every node and every action.
- **Rust draws and acts**: `src/feed.rs` hands the data to the script,
  `src/view.rs` draws the tree as glass and text (egui on top of the shader),
  `src/act.rs` carries out the actions that clicks ask for. The values of
  controls (search text, chosen tabs, editor fields) live in one map that the
  script reads as `data.ui`.
- The app reloads the script when the file changes. A file that does not compile
  falls back to the built-in copy; a function that fails at run time shows its
  error in place of the screen. A screen is rebuilt only when its data changes.

## Settings

The gear at the bottom of the sidebar opens Settings: colour palette (six sets and
your own four colours), typeface (SF Pro, Rounded, Compact, New York, Mono), text size
and weight, glass body, window opacity, frost, motion, soap bubbles, crisp text,
appearance, and the AI that Compose uses. The look is kept in `glass.json` in the
app's data folder (`~/Library/Application Support/vchudaev-dashboard`, or
`VSM_DATA_DIR`). The script reads it as `prefs` in `theme()` and `scene()`; add a
colour set in `palettes()` and it shows up in Settings.

With "Window opacity" below full the window is see-through: the shader writes
alpha, and the macOS window server blurs what is behind the window
(`CGSSetWindowBackgroundBlurRadius`, a private call that terminal apps use too).
Glass panes stay more solid than the open background.

Text is the system font (SF) in the weights macOS uses (400, 590, 700), drawn
unhinted at sub-pixel places with a little stem thickening,
as macOS draws it. "Crisp text" snaps letters to pixels instead.

## Keys

- `Cmd+1` … `Cmd+7`: sections
- `Cmd+,`: Settings
- `Cmd+R`: reload data

## Debug

- `GLASS_SNAPSHOT=<dir>`: write one PNG per section and quit (the screen must be unlocked and awake)
- `GLASS_SECTION=<name>`: start on, or snapshot only, one section
- `GLASS_SNAPSHOT_OPEN=1`: snapshot with the editor panels open
- `GLASS_APPEARANCE=light|dark`: force the appearance
- `GLASS_DO='[["set","apps.filter",1],["apps.open",57]]'`: with a snapshot, run actions first

## Safety

The rules that protect data are in Rust (`src/act.rs`), so a script edit cannot
remove them. A push runs only after `publish.ask` and then `publish.push` for the
same repository: two clicks. A card moves to the Trash only on the second click.
Private fact cards are never written to public targets; that rule lives in the core.
