# Niro

A Miro-style infinite whiteboard, written entirely in Rust as a standalone desktop app.

## Stack

- **UI**: [eframe](https://github.com/emilk/egui) / egui 0.32 — native desktop window, immediate-mode GUI
- **Canvas**: egui `Painter` — shapes, wrapped text, cubic-bezier connectors, pen strokes
- **Document model**: `niro-core` crate — board/items/geometry/hit-testing/undo history, shared and serde-serializable
- **Persistence**: boards saved as JSON in `%LOCALAPPDATA%\Niro\boards\`

## Layout

```
crates/
  core/  Document model (Board, Item, Rect, History) — pure Rust + serde
  app/   eframe desktop app — canvas renderer, tools, toolbar, local storage
```

## Run

```sh
cargo run --release -p niro-app     # or: cargo run -p niro-app for dev build
```

## Controls

- **Chrome**: frameless macOS-style window — traffic lights top-left, drag the top strip to move; tools live in the floating bottom dock
- **Tools**: V select · H hand · S sticky · X text · C connector · P pen · F frame — the four shapes (rect/ellipse/diamond/triangle, hotkeys R/O/D/T) live under the Shapes flyout in the dock
- **Pan**: scroll wheel, middle-drag, space+drag, or Hand tool
- **Zoom**: Ctrl+scroll, pinch, dock −/+/%, Ctrl+= / Ctrl+- / Ctrl+0
- **Edit**: double-click sticky/text/frame to edit; text boxes auto-size to content (Enter = newline, Ctrl+Enter or click away to finish); sticky font scales with note size and text is centered; drag to create shapes; drag corner handles to resize (text height auto-fits after resize)
- **Connectors**: drag from one item to another; arrow toggles in the inspector (select a connector)
- **Inspector**: select an item for the floating right panel — color/fill/stroke/size; multi-select shows align tools
- **Clipboard**: Ctrl+C copy · Ctrl+X cut · Ctrl+V paste
- **Z-order**: Ctrl+] forward · Ctrl+[ backward · To Front/To Back in the inspector or right-click menu
- **Context menu**: right-click an item (or empty canvas) for actions
- **Frames**: F + drag to create; items whose center is inside move with the frame (nested frames included); frames always sit behind other objects; right-click a selection → Create frame; deleting a frame keeps its contents; inspector offers color presets and fixed ratios (16:9, 4:3, 1:1, 9:16, A4)
- **Undo/redo**: Ctrl+Z / Ctrl+Y (or Ctrl+Shift+Z), per-gesture snapshots
- **Other**: Delete, Ctrl+A, Ctrl+D duplicate, arrow keys nudge
- **Save**: auto-saves ~3s after changes; Save / Open / New in the top bar
