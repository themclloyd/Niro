# bolod

An infinite whiteboard, written entirely in Rust as a standalone desktop app.

## Stack

- **UI**: [eframe](https://github.com/emilk/egui) / egui 0.32 — native desktop window, immediate-mode GUI
- **Canvas**: egui `Painter` — shapes, wrapped text, cubic-bezier connectors, pen strokes
- **Document model**: `bolod-core` crate — board/items/geometry/hit-testing/undo history, shared and serde-serializable
- **Persistence**: boards saved as JSON in `%LOCALAPPDATA%\bolod\boards\`

## Layout

```
crates/
  core/  Document model (Board, Item, Rect, History) — pure Rust + serde
  app/   eframe desktop app — canvas renderer, tools, toolbar, local storage
```

## Run

```sh
cargo run --release -p bolod-app     # or: cargo run -p bolod-app for dev build
```

## Controls

- **Chrome**: frameless window with controls at the top right. Drag the gap between the top controls to move the window. Undo and redo sit beside the board name. Creation tools float on the left and move to the bottom in short windows.
- **Tools**: V select · H hand · N sticky · T text · L connector · P pen · E eraser · C comment · F frame · B BPMN — shapes live under the Shapes flyout (rect R, ellipse O, diamond D; triangle via flyout). One-shot tools (sticky/text/shapes/connector/frame) return to Select after one use; pen, eraser and comment stay active
- **Pen & highlighter**: uniform-width strokes (no pressure taper); Shift+drag draws a straight line snapped to 15° increments. The pen flyout toggles Highlighter (translucent marker) and picks color/width; inspector exposes opacity
- **Eraser**: drag across pen strokes to erase the covered parts — strokes split and the longest fragment keeps its id, so connectors survive; a fully covered stroke is deleted
- **Style flyouts**: sticky, text, connector, frame, shapes and pen buttons have a caret that opens a style picker (colors, stroke, arrows, size) — the last-used style applies to every new item and follows inspector/toolbar recolors
- **Pan**: scroll wheel, middle-drag, space+drag, or Hand tool
- **Zoom**: Ctrl+scroll, pinch, bottom-right HUD (− / % / + / fit-to-content), Ctrl+= / Ctrl+- / Ctrl+0; "Zoom to fit" also in the canvas right-click menu
- **Edit**: double-click sticky/text/frame to edit; text boxes auto-size to content (Enter = newline, Ctrl+Enter or click away to finish); sticky font scales with note size and text is centered; drag to create shapes; drag corner handles to resize (text height auto-fits after resize)
- **Connectors**: drag from one item to another; arrow toggles in the inspector (select a connector)
- **Inspector**: select an item for the floating right panel — color/fill/stroke/size; multi-select shows align tools
- **Clipboard**: Ctrl+C copy · Ctrl+X cut · Ctrl+V paste
- **Z-order**: Ctrl+] forward · Ctrl+[ backward · To Front/To Back in the inspector or right-click menu
- **Context menu**: right-click an item (or empty canvas) for actions
- **Frames**: F + drag to create; items whose center is inside move with the frame (nested frames included); frames always sit behind other objects; right-click a selection → Create frame; deleting a frame keeps its contents; inspector offers color presets and fixed ratios (16:9, 4:3, 1:1, 9:16, A4)
- **Undo/redo**: Ctrl+Z / Ctrl+Y (or Ctrl+Shift+Z), per-gesture snapshots
- **Other**: Delete, Ctrl+A, Ctrl+D duplicate, arrow keys nudge
- **Save**: auto-saves ~3s after changes; Save in the floating controls. Choose Boards to open or create a board
