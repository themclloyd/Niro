# bolod

Miro-style infinite whiteboard — standalone Rust desktop app (eframe/egui). See README.md.

## Commands

- Run dev: `cargo run -p bolod-app`
- Run release: `cargo run --release -p bolod-app`
- Check: `cargo check -p bolod-app`

## Notes

- Boards persist as JSON in `%LOCALAPPDATA%\bolod\boards\` (see `crates/app/src/store.rs`).
- Undo/redo is snapshot-based (`bolod_core::History`); checkpoint once per gesture via `Editor::checkpoint()`.
- Canvas renders every frame from `Editor` state in `crates/app/src/paint.rs`; input in `input.rs`.
- `bolod-core` is UI-agnostic — keep it free of egui/eframe deps.
