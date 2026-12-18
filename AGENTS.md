# Niro

Miro-style infinite whiteboard — standalone Rust desktop app (eframe/egui). See README.md.

## Commands

- Run dev: `cargo run -p niro-app`
- Run release: `cargo run --release -p niro-app`
- Check: `cargo check -p niro-app`

## Notes

- Boards persist as JSON in `%LOCALAPPDATA%\Niro\boards\` (see `crates/app/src/store.rs`).
- Undo/redo is snapshot-based (`niro_core::History`); checkpoint once per gesture via `Editor::checkpoint()`.
- Canvas renders every frame from `Editor` state in `crates/app/src/paint.rs`; input in `input.rs`.
- `niro-core` is UI-agnostic — keep it free of egui/eframe deps.
