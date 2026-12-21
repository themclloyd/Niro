use bolod_core::*;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default)]
pub struct Camera {
    /// Offset of the world origin in canvas-local screen px.
    pub off_x: f64,
    pub off_y: f64,
    pub zoom: f64,
}

impl Camera {
    pub fn to_screen(&self, p: Point, origin: egui::Pos2) -> egui::Pos2 {
        egui::pos2(
            (origin.x as f64 + p.x * self.zoom + self.off_x) as f32,
            (origin.y as f64 + p.y * self.zoom + self.off_y) as f32,
        )
    }
    pub fn to_screen_rect(&self, r: Rect, origin: egui::Pos2) -> egui::Rect {
        let a = self.to_screen(Point::new(r.x, r.y), origin);
        let b = self.to_screen(Point::new(r.right(), r.bottom()), origin);
        egui::Rect::from_min_max(a, b)
    }
    pub fn to_world(&self, s: egui::Pos2, origin: egui::Pos2) -> Point {
        Point::new(
            (s.x as f64 - origin.x as f64 - self.off_x) / self.zoom,
            (s.y as f64 - origin.y as f64 - self.off_y) / self.zoom,
        )
    }
    pub fn zoom_at(&mut self, cursor: egui::Pos2, origin: egui::Pos2, factor: f64) {
        let c = (
            cursor.x as f64 - origin.x as f64,
            cursor.y as f64 - origin.y as f64,
        );
        let wx = (c.0 - self.off_x) / self.zoom;
        let wy = (c.1 - self.off_y) / self.zoom;
        let new_zoom = (self.zoom * factor).clamp(0.05, 8.0);
        self.zoom = new_zoom;
        self.off_x = c.0 - wx * new_zoom;
        self.off_y = c.1 - wy * new_zoom;
    }
    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        self.off_x += dx;
        self.off_y += dy;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Hand,
    Sticky,
    Rect,
    Ellipse,
    Diamond,
    Triangle,
    Text,
    Connector,
    Pen,
    /// Precision eraser (Miro): drag across pen strokes to erase the
    /// covered parts; stays active like the pen until another tool.
    Eraser,
    Frame,
    /// Comment pin (Miro comments) — click canvas to drop a pin.
    Comment,
    /// Emoji sticker — click canvas to drop the picked emoji as a PNG
    /// media item.
    Emoji,
}

impl Tool {
    pub const ALL: [Tool; 14] = [
        Tool::Select,
        Tool::Hand,
        Tool::Sticky,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Diamond,
        Tool::Triangle,
        Tool::Text,
        Tool::Connector,
        Tool::Pen,
        Tool::Eraser,
        Tool::Frame,
        Tool::Comment,
        Tool::Emoji,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Hand => "Hand",
            Tool::Sticky => "Sticky note",
            Tool::Rect => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Diamond => "Diamond",
            Tool::Triangle => "Triangle",
            Tool::Text => "Text",
            Tool::Connector => "Connector",
            Tool::Pen => "Pen",
            Tool::Eraser => "Eraser",
            Tool::Frame => "Frame",
            Tool::Comment => "Comment",
            Tool::Emoji => "Emoji",
        }
    }
    /// Miro hotkeys: V/H select-hand, T text, N sticky, R/O shapes,
    /// L connector, P pen, E eraser, C comment, F frame.
    pub fn key_char(self) -> &'static str {
        match self {
            Tool::Select => "V",
            Tool::Hand => "H",
            Tool::Sticky => "N",
            Tool::Rect => "R",
            Tool::Ellipse => "O",
            Tool::Diamond => "D",
            // Miro binds no hotkey to triangle — it lives in the shapes flyout
            Tool::Triangle => "",
            Tool::Text => "T",
            Tool::Connector => "L",
            Tool::Pen => "P",
            Tool::Eraser => "E",
            Tool::Frame => "F",
            Tool::Comment => "C",
            Tool::Emoji => "M",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Drag {
    Pan {
        last: egui::Pos2,
    },
    Move {
        start: Point,
        orig: Vec<(Id, Item)>,
        moved: bool,
    },
    Marquee {
        start: Point,
        current: Point,
        additive: bool,
    },
    Resize {
        item: Id,
        handle: usize,
        orig: Rect,
        moved: bool,
    },
    PendingShape {
        kind: ShapeKind,
        start: Point,
        current: Point,
    },
    PendingSticky {
        start: Point,
        current: Point,
    },
    PendingFrame {
        start: Point,
        current: Point,
    },
    PendingText {
        pos: Point,
    },
    Connector {
        from: Endpoint,
        current: Point,
    },
    /// Dragging one endpoint of an existing connector to reconnect it.
    /// `end`: 0 = from, 1 = to.
    ConnectorEnd {
        id: Id,
        end: usize,
        current: Point,
    },
    /// Freehand pen stroke in progress. `widths` parallels `points`
    /// (uniform pen width today; kept per-point so pressure-sensitive
    /// brushes can taper later without a format change).
    Pen {
        points: Vec<Point>,
        widths: Vec<f64>,
    },
    /// Precision eraser drag (Miro): `pos` is the cursor in screen px
    /// for the eraser-circle preview; `checkpointed` latches the undo
    /// snapshot so a swipe that hits nothing leaves no empty step.
    Eraser {
        pos: egui::Pos2,
        checkpointed: bool,
    },
}

#[derive(Clone, Debug)]
pub struct EditTarget {
    pub id: Id,
    pub kind: EditKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    HCenter,
    Right,
    Top,
    VCenter,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Sticky,
    Text,
    FrameName,
    ShapeText,
    /// Edits the newest message of a comment thread.
    Comment,
}

#[derive(Clone)]
pub struct Doc {
    pub board: Board,
    pub history: History,
}

impl Doc {
    pub fn new(name: &str) -> Self {
        Self {
            board: Board::new(name),
            history: History::new(100),
        }
    }
    pub fn checkpoint(&mut self) {
        self.history.checkpoint(&self.board);
    }
    pub fn undo(&mut self) -> bool {
        if let Some(b) = self.history.undo(&self.board) {
            self.board = b;
            self.board.frames_on_bottom();
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(b) = self.history.redo(&self.board) {
            self.board = b;
            self.board.frames_on_bottom();
            true
        } else {
            false
        }
    }
}

pub struct Editor {
    pub doc: Doc,
    pub cam: Camera,
    pub tool: Tool,
    pub selection: Vec<Id>,
    pub drag: Option<Drag>,
    pub edit: Option<EditTarget>,
    pub edit_text: String,
    /// Whether the open editor has received keyboard focus yet.
    pub edit_focused: bool,
    pub dirty: bool,
    pub status: String,
    pub space_pan: bool,
    pub board_path: Option<PathBuf>,
    /// Canvas area in screen coords, set every frame.
    pub canvas_rect: Option<egui::Rect>,
    /// Internal clipboard of copied items.
    pub clipboard: Vec<Item>,
    /// Key identifying what is currently on the system clipboard.
    pub clipboard_key: Option<String>,
    /// Screen rects of floating UI (dock, inspector, hud) — canvas input
    /// ignores pointer events inside these.
    pub floating_rects: Vec<egui::Rect>,
    /// Item under the cursor at the moment the context menu was opened
    /// (None = canvas). Captured once so the menu doesn't follow the mouse.
    pub menu_item: Option<Id>,
    /// Group the user has double-clicked "into" — its members become
    /// individually clickable until the user clicks out or presses Esc.
    pub active_group: Option<Id>,
    /// Current pen style — applies to every stroke drawn while the pen
    /// tool is active (Miro keeps the last-used style).
    pub pen_color: String,
    pub pen_width: f64,
    pub eraser_radius: f64,
    /// 1.0 for the pen, ~0.35 for the highlighter (Miro's translucent
    /// marker variant of the pen).
    pub pen_opacity: f64,
    /// Decoded media textures, keyed by item id.
    pub media_textures: std::cell::RefCell<std::collections::HashMap<Id, egui::TextureHandle>>,
    /// Emoji preset the Emoji tool drops (picked in the dock flyout).
    pub emoji: String,
    /// Last-used sticky style — Miro keeps each tool's style so the next
    /// note/shape/line comes out looking the same.
    pub sticky_color: StickyColor,
    pub sticky_custom: Option<String>,
    /// Last-used text style for the Text tool.
    pub text_size: f64,
    pub text_color: String,
    /// `"handwriting"` or `""` (default sans).
    pub text_font: String,
    /// Last-used connector style.
    pub conn_color: String,
    pub conn_width: f64,
    pub conn_arrow_start: bool,
    pub conn_arrow_end: bool,
    /// Last-used shape style.
    pub shape_fill: Option<String>,
    pub shape_stroke: String,
    pub shape_width: f64,
    /// Last-used frame color.
    pub frame_color: String,
    pub frame_ratio: Option<f64>,
    /// Ephemeral chat bubble — typing on empty canvas (Miro "start typing
    /// on an empty canvas"). Cleared on send, Esc, click-away, or timeout.
    pub chat: Option<ChatBubble>,
    /// Find & replace panel visibility (Ctrl+F).
    pub find_open: bool,
    /// Alignment guide lines (world coords) shown while dragging items.
    pub snap_lines: Vec<SnapLine>,
    /// Display name used as the author on new comments.
    pub user_name: String,
    /// Files being dragged over the canvas (for preview).
    pub dragged_files: Vec<std::path::PathBuf>,
    /// Position where dragged files will be dropped (screen coords).
    pub drag_hover_pos: Option<egui::Pos2>,
}

/// A transient message bubble anchored at a world position.
#[derive(Clone, Debug)]
pub struct ChatBubble {
    pub pos: Point,
    pub text: String,
    /// `ctx.input(|i| i.time)` when the bubble was last typed into.
    pub born: f64,
}

/// One alignment guide shown during a move drag. `V` = vertical line at
/// world x, `H` = horizontal line at world y.
#[derive(Clone, Copy, Debug)]
pub enum SnapLine {
    V(f64),
    H(f64),
}

/// Which text field of an item a find match lives in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindField {
    Sticky,
    Shape,
    Text,
    Frame,
    Group,
    LinkLabel,
    LinkUrl,
    /// `aux` indexes into the comment's message list.
    Comment,
}

/// A single find-and-replace match: a byte range inside one item's text.
#[derive(Clone, Debug)]
pub struct FindMatch {
    pub id: Id,
    pub field: FindField,
    /// Message index for `FindField::Comment`, 0 otherwise.
    pub aux: usize,
    pub start: usize,
    pub end: usize,
}

/// Byte ranges of case-insensitive substring matches. Compares on
/// lowercased chars so multi-byte UTF-8 never produces invalid slices.
fn find_ranges(text: &str, query: &str) -> Vec<(usize, usize)> {
    let q: Vec<char> = query
        .trim()
        .chars()
        .flat_map(|c| c.to_lowercase())
        .collect();
    if q.is_empty() {
        return Vec::new();
    }
    // (byte_start, byte_end, lowercased char) per char; a char that
    // lowercases to several chars shares the same byte range
    let mut chars: Vec<(usize, usize, char)> = Vec::new();
    for (bi, c) in text.char_indices() {
        let end = bi + c.len_utf8();
        for lc in c.to_lowercase() {
            chars.push((bi, end, lc));
        }
    }
    let n = q.len();
    if chars.len() < n {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..=chars.len() - n {
        if chars[i..i + n].iter().map(|t| t.2).eq(q.iter().copied()) {
            out.push((chars[i].0, chars[i + n - 1].1));
        }
    }
    out
}

/// Current unix time in seconds (comment timestamps).
pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

const MIN_SIZE: f64 = 12.0;
pub const MIN_SIZE_APP: f64 = MIN_SIZE;

/// Color used for newly created frames (border + tint share the hue).
pub const DEFAULT_FRAME_COLOR: &str = "#3b47e8";
/// Precision-eraser reach in screen pixels (Miro's eraser is a fixed
/// screen-size circle, not zoom-dependent).
pub const ERASER_PX: f64 = 12.0;
/// Preset colors for the pen tool's style flyout (Miro pen palette).
pub const PEN_COLORS: [&str; 8] = [
    "#1c1917", // ink
    "#ef4444", // red
    "#f97316", // orange
    "#eab308", // yellow
    "#22c55e", // green
    "#3b82f6", // blue
    "#8b5cf6", // purple
    "#ec4899", // pink
];
/// Preset stroke widths (world units) for the pen tool: thin / medium / thick.
pub const PEN_WIDTHS: [f64; 3] = [1.0, 2.0, 4.0];
/// Preset frame colors, Miro-palette style. The inspector also offers a
/// free-form picker for anything else.
pub const FRAME_COLORS: [&str; 8] = [
    DEFAULT_FRAME_COLOR,
    "#22c55e", // green
    "#eab308", // yellow
    "#f97316", // orange
    "#ec4899", // pink
    "#8b5cf6", // purple
    "#14b8a6", // teal
    "#64748b", // slate
];
/// Preset text colors for the Text tool flyout and inspector.
pub const TEXT_COLORS: [&str; 8] = [
    "#1c1917", // ink
    "#57534e", // stone
    "#dc2626", // red
    "#ea580c", // orange
    "#16a34a", // green
    "#2563eb", // blue
    "#7c3aed", // violet
    "#db2777", // pink
];
/// Preset fills for new shapes — pastels like Miro's shape picker.
/// `None` (no fill) is offered alongside these.
pub const SHAPE_FILLS: [&str; 7] = [
    "#ffffff", // white
    "#dbeafe", // blue
    "#dcfce7", // green
    "#fef9c3", // yellow
    "#fee2e2", // red
    "#f3e8ff", // violet
    "#ffedd5", // orange
];
/// Stroke widths for shapes and connectors (world units).
pub const LINE_WIDTHS: [f64; 4] = [0.5, 1.0, 2.0, 4.0];
/// Font size presets for the Text tool flyout and inspector.
pub const TEXT_SIZES: [f64; 5] = [16.0, 24.0, 32.0, 48.0, 72.0];

impl Editor {
    pub fn new() -> Self {
        Self {
            doc: Doc::new("Untitled board"),
            cam: Camera {
                off_x: 0.0,
                off_y: 0.0,
                zoom: 1.0,
            },
            tool: Tool::Select,
            selection: Vec::new(),
            drag: None,
            edit: None,
            edit_text: String::new(),
            edit_focused: false,
            dirty: false,
            status: String::new(),
            space_pan: false,
            board_path: None,
            canvas_rect: None,
            clipboard: Vec::new(),
            clipboard_key: None,
            floating_rects: Vec::new(),
            menu_item: None,
            active_group: None,
            pen_color: PEN_COLORS[0].into(),
            pen_width: PEN_WIDTHS[1],
            eraser_radius: ERASER_PX,
            pen_opacity: 1.0,
            media_textures: std::cell::RefCell::new(std::collections::HashMap::new()),
            emoji: "😀".into(),
            sticky_color: StickyColor::Yellow,
            sticky_custom: None,
            text_size: 28.0,
            text_color: "#1c1917".into(),
            text_font: "handwriting".into(),
            conn_color: "#1c1917".into(),
            conn_width: 0.5,
            conn_arrow_start: false,
            conn_arrow_end: true,
            shape_fill: Some("#ffffff".into()),
            shape_stroke: "#1c1917".into(),
            shape_width: 0.5,
            frame_color: DEFAULT_FRAME_COLOR.into(),
            frame_ratio: None,
            chat: None,
            find_open: false,
            snap_lines: Vec::new(),
            user_name: "You".into(),
            dragged_files: Vec::new(),
            drag_hover_pos: None,
        }
    }

    pub fn canvas_rect(&self) -> Option<egui::Rect> {
        self.canvas_rect
    }

    pub fn add_floating_rect(&mut self, r: egui::Rect) {
        self.floating_rects.push(r);
    }

    /// Whether a screen point is inside a floating UI panel.
    pub fn blocked_at(&self, p: egui::Pos2) -> bool {
        self.floating_rects.iter().any(|r| r.contains(p))
    }

    pub fn canvas_origin(&self) -> egui::Pos2 {
        self.canvas_rect
            .map(|r| r.min)
            .unwrap_or(egui::pos2(0.0, 0.0))
    }

    pub fn checkpoint(&mut self) {
        self.doc.checkpoint();
    }

    /// Drop the current emoji preset onto the canvas as a PNG media item
    /// centered on `world`.
    /// Falls back to a plain text item where rasterization is
    /// unavailable (non-Windows).
    pub fn drop_emoji(&mut self, world: Point) {
        use crate::emoji::{emoji_png, EMOJI_SIZE};
        self.checkpoint();
        let id = new_id();
        let item = match emoji_png(&self.emoji) {
            Some(png) => Item::Media {
                id: id.clone(),
                rect: Rect::new(
                    world.x - EMOJI_SIZE / 2.0,
                    world.y - EMOJI_SIZE / 2.0,
                    EMOJI_SIZE,
                    EMOJI_SIZE,
                ),
                mime: "image/png".into(),
                name: "emoji.png".into(),
                data: std::sync::Arc::from(png.as_slice()),
            },
            None => Item::Text {
                id: id.clone(),
                rect: Rect::new(
                    world.x - EMOJI_SIZE / 2.0,
                    world.y - EMOJI_SIZE / 2.6,
                    EMOJI_SIZE,
                    EMOJI_SIZE / 1.3,
                ),
                text: self.emoji.clone(),
                font_size: 110.0,
                color: "#1c1917".into(),
                font_family: String::new(),
            },
        };
        self.doc.board.add(item);
        self.selection = vec![id];
        self.dirty = true;
        self.status = "Added emoji".into();
    }

    /// Ids that actually move when the current selection moves:
    /// selection plus frame contents. Frame membership is transitive —
    /// a nested frame and its contents move with the outer frame (Miro).
    /// Connectors never move (they re-anchor through their endpoints).
    pub fn move_set(&self) -> Vec<Id> {
        let mut set: Vec<Id> = self
            .selection
            .iter()
            .filter(|id| {
                !matches!(self.doc.board.item(id), Some(Item::Connector { .. }))
            })
            .cloned()
            .collect();
        // Expand to a fixpoint: each frame in the set drags in every item
        // whose center it contains (including nested frames, whose own
        // contents are picked up on the next pass), and each group drags
        // in its explicit members.
        loop {
            let mut added = false;
            let frames: Vec<Rect> = set
                .iter()
                .filter_map(|id| match self.doc.board.item(id) {
                    Some(Item::Frame { rect, .. }) => Some(*rect),
                    _ => None,
                })
                .collect();
            if !frames.is_empty() {
                for item in &self.doc.board.items {
                    if set.iter().any(|s| s == item.id())
                        || !item.participates_in_frames()
                        || matches!(item, Item::Connector { .. })
                    {
                        continue;
                    }
                    let c = item.rect().center();
                    if frames.iter().any(|f| f.contains(c)) {
                        set.push(item.id().clone());
                        added = true;
                    }
                }
            }
            let groups: Vec<Id> = set
                .iter()
                .filter(|id| {
                    matches!(self.doc.board.item(id), Some(Item::Group { .. }))
                })
                .cloned()
                .collect();
            for g in groups {
                for m in self.doc.board.group_members(&g) {
                    if !set.contains(&m)
                        && !matches!(self.doc.board.item(&m), Some(Item::Connector { .. }))
                    {
                        set.push(m);
                        added = true;
                    }
                }
            }
            if !added {
                break;
            }
        }
        set.sort();
        set.dedup();
        set
    }

    /// Selection expanded like `move_set` but keeping connectors — used by
    /// copy/duplicate so a frame clones together with its contents, arrows
    /// included.
    fn copy_set(&self) -> Vec<Id> {
        let mut ids = self.move_set();
        for id in &self.selection {
            if matches!(self.doc.board.item(id), Some(Item::Connector { .. }))
                && !ids.contains(id)
            {
                ids.push(id.clone());
            }
        }
        // Pull in connectors whose both ends attach to copied items —
        // e.g. arrows drawn inside a duplicated frame. Iterate so
        // connector-to-connector chains are fully captured.
        loop {
            let added: Vec<Id> = self
                .doc
                .board
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Connector { id, from, to, .. }
                        if !ids.contains(id)
                            && ids.contains(&from.item)
                            && ids.contains(&to.item) =>
                    {
                        Some(id.clone())
                    }
                    _ => None,
                })
                .collect();
            if added.is_empty() {
                break;
            }
            ids.extend(added);
        }
        ids
    }

    /// Miro "Create frame": wrap the current selection in a new frame.
    /// Contents keep their positions — membership is geometric, so they
    /// are inside the moment the frame exists.
    pub fn create_frame_from_selection(&mut self) {
        let ids = self.selection.clone();
        if ids.is_empty() {
            return;
        }
        let mut union: Option<Rect> = None;
        for id in &ids {
            let Some(item) = self.doc.board.item(id) else {
                continue;
            };
            let r = self.doc.board.item_bounds(item);
            if r.w <= 0.0 || r.h <= 0.0 {
                continue;
            }
            union = Some(match union {
                Some(u) => u.union(&r),
                None => r,
            });
        }
        let Some(u) = union else { return };
        // padding leaves room for the title along the top edge
        let pad_x = 24.0;
        let pad_top = 52.0;
        let pad_bottom = 24.0;
        let rect = Rect::new(
            u.x - pad_x,
            u.y - pad_top,
            u.w + 2.0 * pad_x,
            u.h + pad_top + pad_bottom,
        );
        self.checkpoint();
        let n = self
            .doc
            .board
            .items
            .iter()
            .filter(|i| matches!(i, Item::Frame { .. }))
            .count()
            + 1;
        let id = new_id();
        self.doc.board.add(Item::Frame {
            id: id.clone(),
            rect,
            name: format!("Frame {}", n),
            color: self.frame_color.clone(),
            ratio: None,
        });
        self.selection = vec![id.clone()];
        self.open_edit(id, EditKind::FrameName);
        self.dirty = true;
        self.status = "Frame created — rename it or press Esc".into();
    }

    /// Keep cells editable using the board's existing shape and group tools.
    pub fn insert_table(&mut self, center: Point, rows: usize, cols: usize) {
        let (w, h) = (144.0, 52.0);
        let width = w * cols as f64;
        let height = h * rows as f64;
        let x = center.x - width / 2.0;
        let y = center.y - height / 2.0;
        self.checkpoint();
        let mut members = Vec::new();
        for row in 0..rows {
            for col in 0..cols {
                let id = new_id();
                members.push(id.clone());
                self.doc.board.add(Item::Shape {
                    id,
                    rect: Rect::new(x + col as f64 * w, y + row as f64 * h, w, h),
                    kind: ShapeKind::Rect,
                    fill: Some(match row {
                        0 => "#E0E7FF",
                        n if n % 2 == 0 => "#F6F8FC",
                        _ => "#FFFFFF",
                    }.into()),
                    stroke: "#CBD5E1".into(),
                    stroke_width: 1.0,
                    text: String::new(),
                });
            }
        }
        let id = new_id();
        self.doc.board.add(Item::Group {
            id: id.clone(),
            rect: Rect::new(x - GROUP_PAD, y - GROUP_PAD, width + 2.0 * GROUP_PAD, height + 2.0 * GROUP_PAD),
            name: "Table".into(),
            table: true,
            collapsed: false,
            members,
        });
        self.selection = vec![id];
        self.active_group = None;
        self.tool = Tool::Select;
        self.dirty = true;
        self.status = "Click a cell to type · Tab moves across · Enter moves down".into();
    }

    /// Miro "Group" (Ctrl+G): nest the selection into one clickable unit.
    /// Members stay regular items; the group owns their bounding box,
    /// which `sync_group_rects` keeps up to date.
    pub fn group_selection(&mut self) {
        let mut members: Vec<Id> = Vec::new();
        for id in &self.selection {
            let ok = matches!(
                self.doc.board.item(id),
                Some(i) if !matches!(i, Item::Connector { .. })
            );
            if ok && !members.contains(id) {
                members.push(id.clone());
            }
        }
        if members.len() < 2 {
            self.status = "Select at least two items to group".into();
            return;
        }
        let mut union: Option<Rect> = None;
        for id in &members {
            if let Some(item) = self.doc.board.item(id) {
                let r = self.doc.board.item_bounds(item);
                if r.w > 0.0 && r.h > 0.0 {
                    union = Some(match union {
                        Some(u) => u.union(&r),
                        None => r,
                    });
                }
            }
        }
        let Some(b) = union else { return };
        self.checkpoint();
        let n = self
            .doc
            .board
            .items
            .iter()
            .filter(|i| matches!(i, Item::Group { .. }))
            .count()
            + 1;
        let id = new_id();
        self.doc.board.add(Item::Group {
            id: id.clone(),
            rect: Rect::new(
                b.x - GROUP_PAD,
                b.y - GROUP_PAD,
                b.w + 2.0 * GROUP_PAD,
                b.h + 2.0 * GROUP_PAD,
            ),
            name: format!("Group {}", n),
            table: false,
            collapsed: false,
            members,
        });
        self.selection = vec![id];
        self.active_group = None;
        self.dirty = true;
        self.status = "Grouped — double-click to look inside".into();
    }

    /// Remove the selected groups; their members stay on the board.
    pub fn ungroup_selection(&mut self) {
        let ids: Vec<Id> = self
            .selection
            .iter()
            .filter(|id| matches!(self.doc.board.item(id), Some(Item::Group { .. })))
            .cloned()
            .collect();
        if ids.is_empty() {
            self.status = "No group selected".into();
            return;
        }
        self.checkpoint();
        for gid in &ids {
            self.doc.board.remove(gid);
            // drop membership references in any parent groups
            for item in &mut self.doc.board.items {
                if let Item::Group { members, .. } = item {
                    members.retain(|m| m != gid);
                }
            }
        }
        if self
            .active_group
            .as_ref()
            .is_some_and(|g| ids.contains(g))
        {
            self.active_group = None;
        }
        self.selection.retain(|s| !ids.contains(s));
        self.sync_group_rects();
        self.dirty = true;
        self.status = "Ungrouped".into();
    }

    /// Collapse/expand the selected groups — collapsing hides members and
    /// renders a compact chip to save canvas space.
    pub fn toggle_group_collapse(&mut self) {
        let any = self
            .selection
            .iter()
            .any(|id| matches!(self.doc.board.item(id), Some(Item::Group { .. })));
        if !any {
            return;
        }
        self.checkpoint();
        let mut collapsed = false;
        for id in &self.selection {
            if let Some(Item::Group {
                collapsed: slot, ..
            }) = self.doc.board.item_mut(id)
            {
                *slot = !*slot;
                collapsed = *slot;
            }
        }
        self.dirty = true;
        self.status = if collapsed {
            "Group collapsed".into()
        } else {
            "Group expanded".into()
        };
    }

    /// Recompute every group's bounding box from its members and drop
    /// dangling memberships / emptied groups. No-op on boards without
    /// groups; runs to a fixpoint so nested groups settle.
    pub fn sync_group_rects(&mut self) {
        if !self
            .doc
            .board
            .items
            .iter()
            .any(|i| matches!(i, Item::Group { .. }))
        {
            return;
        }
        let mut changed = false;
        {
            let live: std::collections::HashSet<Id> =
                self.doc.board.items.iter().map(|i| i.id().clone()).collect();
            for item in &mut self.doc.board.items {
                if let Item::Group { members, .. } = item {
                    let n = members.len();
                    members.retain(|m| live.contains(m));
                    changed |= members.len() != n;
                }
            }
        }
        for _ in 0..32 {
            let updates: Vec<(Id, Rect)> = self
                .doc
                .board
                .items
                .iter()
                .filter_map(|i| {
                    let Item::Group { id, members, .. } = i else {
                        return None;
                    };
                    let mut u: Option<Rect> = None;
                    for m in members {
                        if let Some(mi) = self.doc.board.item(m) {
                            let r = self.doc.board.item_bounds(mi);
                            if r.w > 0.0 && r.h > 0.0 {
                                u = Some(match u {
                                    Some(a) => a.union(&r),
                                    None => r,
                                });
                            }
                        }
                    }
                    u.map(|b| {
                        (
                            id.clone(),
                            Rect::new(
                                b.x - GROUP_PAD,
                                b.y - GROUP_PAD,
                                b.w + 2.0 * GROUP_PAD,
                                b.h + 2.0 * GROUP_PAD,
                            ),
                        )
                    })
                })
                .collect();
            let mut any = false;
            for (id, r) in updates {
                if let Some(Item::Group { rect, .. }) = self.doc.board.item_mut(&id) {
                    if *rect != r {
                        *rect = r;
                        any = true;
                        changed = true;
                    }
                }
            }
            if !any {
                break;
            }
        }
        let before = self.doc.board.items.len();
        self.doc
            .board
            .items
            .retain(|i| !matches!(i, Item::Group { members, .. } if members.is_empty()));
        changed |= self.doc.board.items.len() != before;
        if changed {
            self.dirty = true;
        }
    }

    pub fn delete_selection(&mut self) {
        // Miro rule: deleting a frame removes only the frame — its contents
        // stay on the board. Only explicitly selected items are deleted;
        // frame contents are *not* swept in (that's move_set's job).
        let mut ids = self.selection.clone();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for id in &ids {
            self.doc.board.remove(id);
        }
        // drop connectors with dangling endpoints; removing one connector
        // can orphan connectors attached to it, so iterate to a fixpoint
        loop {
            let dangling: Vec<Id> = self
                .doc
                .board
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Connector { id, from, to, .. }
                        if self.doc.board.item(&from.item).is_none()
                            || self.doc.board.item(&to.item).is_none() =>
                    {
                        Some(id.clone())
                    }
                    _ => None,
                })
                .collect();
            if dangling.is_empty() {
                break;
            }
            for id in dangling {
                self.doc.board.remove(&id);
            }
        }
        self.sync_group_rects();
        self.selection.clear();
        self.dirty = true;
    }

    pub fn duplicate_selection(&mut self) {
        // copy_set includes frame contents: duplicating a frame clones the
        // whole slide, like Miro.
        let ids = self.copy_set();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        let mut remap = std::collections::HashMap::new();
        let mut clones: Vec<Item> = Vec::new();
        for id in &ids {
            if let Some(item) = self.doc.board.item(id).cloned() {
                let mut c = item;
                let nid = new_id();
                remap.insert(id.clone(), nid.clone());
                *c.id_mut() = nid;
                c.translate(24.0, 24.0);
                clones.push(c);
            }
        }
        clones.retain(|c| match c {
            Item::Connector { from, to, .. } => {
                remap.contains_key(&from.item) && remap.contains_key(&to.item)
            }
            _ => true,
        });
        for c in &mut clones {
            if let Item::Connector { from, to, .. } = c {
                from.item = remap[&from.item].clone();
                to.item = remap[&to.item].clone();
            }
            if let Item::Group { members, .. } = c {
                *members = members
                    .iter()
                    .filter_map(|m| remap.get(m).cloned())
                    .collect();
            }
        }
        self.selection = clones.iter().map(|c| c.id().clone()).collect();
        for c in clones {
            self.doc.board.add(c);
        }
        self.sync_group_rects();
        self.dirty = true;
    }

    /// Copy the current selection (including connectors, and frame
    /// contents when a frame is selected) to the clipboard.
    pub fn copy_selection(&mut self) {
        let mut items: Vec<Item> = self
            .copy_set()
            .iter()
            .filter_map(|id| self.doc.board.item(id).cloned())
            .collect();
        // keep only connectors whose endpoints are also copied
        let copied: std::collections::HashSet<Id> = items.iter().map(|i| i.id().clone()).collect();
        items.retain(|i| match i {
            Item::Connector { from, to, .. } => {
                copied.contains(&from.item) && copied.contains(&to.item)
            }
            _ => true,
        });
        self.clipboard = items;
        self.status = format!("Copied {} item(s)", self.clipboard.len());
    }

    pub fn cut_selection(&mut self) {
        // Cut removes exactly what was copied — for a frame that's the
        // frame plus its contents (delete_selection alone would leave the
        // contents behind while they're also on the clipboard).
        let ids = self.copy_set();
        self.copy_selection();
        if ids.is_empty() {
            return;
        }
        self.selection = ids;
        self.delete_selection();
    }

    /// Paste clipboard contents offset by (+24, +24) with fresh ids.
    pub fn paste(&mut self) {
        self.paste_offset(24.0, 24.0);
    }

    pub fn paste_offset(&mut self, dx: f64, dy: f64) {
        if self.clipboard.is_empty() {
            return;
        }
        self.checkpoint();
        let mut remap = std::collections::HashMap::new();
        let mut clones: Vec<Item> = Vec::new();
        for item in &self.clipboard {
            let mut c = item.clone();
            let nid = new_id();
            remap.insert(c.id().clone(), nid.clone());
            *c.id_mut() = nid;
            c.translate(dx, dy);
            clones.push(c);
        }
        clones.retain(|c| match c {
            Item::Connector { from, to, .. } => {
                remap.contains_key(&from.item) && remap.contains_key(&to.item)
            }
            _ => true,
        });
        for c in &mut clones {
            if let Item::Connector { from, to, .. } = c {
                from.item = remap[&from.item].clone();
                to.item = remap[&to.item].clone();
            }
            if let Item::Group { members, .. } = c {
                *members = members
                    .iter()
                    .filter_map(|m| remap.get(m).cloned())
                    .collect();
            }
        }
        self.selection = clones.iter().map(|c| c.id().clone()).collect();
        for c in clones {
            self.doc.board.add(c);
        }
        self.sync_group_rects();
        self.dirty = true;
        self.status = "Pasted".into();
    }

    /// Move selected items up/down the z-order by one layer.
    pub fn z_step(&mut self, forward: bool) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        let n = self.doc.board.items.len();
        let mut idxs: Vec<usize> = self
            .selection
            .iter()
            .filter_map(|id| self.doc.board.items.iter().position(|i| i.id() == id))
            .collect();
        idxs.sort_unstable();
        if forward {
            for &i in idxs.iter().rev() {
                if i + 1 < n && !self.selection.contains(self.doc.board.items[i + 1].id()) {
                    self.doc.board.items.swap(i, i + 1);
                }
            }
        } else {
            for &i in &idxs {
                if i > 0 && !self.selection.contains(self.doc.board.items[i - 1].id()) {
                    self.doc.board.items.swap(i, i - 1);
                }
            }
        }
        // frames always stay behind board objects regardless of z-steps
        self.doc.board.frames_on_bottom();
        self.dirty = true;
    }

    pub fn bring_to_front(&mut self) {
        self.z_restack(true);
    }

    pub fn send_to_back(&mut self) {
        self.z_restack(false);
    }

    fn z_restack(&mut self, front: bool) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        let mut selected: Vec<Item> = Vec::new();
        let mut rest: Vec<Item> = Vec::new();
        for item in std::mem::take(&mut self.doc.board.items) {
            if self.selection.contains(item.id()) {
                selected.push(item);
            } else {
                rest.push(item);
            }
        }
        if front {
            rest.extend(selected);
            self.doc.board.items = rest;
        } else {
            selected.extend(rest);
            self.doc.board.items = selected;
        }
        self.doc.board.frames_on_bottom();
        self.dirty = true;
    }

    /// Align the move set to its collective bounding box.
    pub fn align_selection(&mut self, mode: Align) {
        let ids = self.move_set();
        if ids.len() < 2 {
            return;
        }
        let mut union: Option<Rect> = None;
        for id in &ids {
            if let Some(item) = self.doc.board.item(id) {
                if matches!(item, Item::Connector { .. }) {
                    continue;
                }
                let r = item.rect();
                union = Some(match union {
                    Some(u) => u.union(&r),
                    None => r,
                });
            }
        }
        let Some(u) = union else { return };
        self.checkpoint();
        for id in &ids {
            let Some(item) = self.doc.board.item(id).cloned() else {
                continue;
            };
            if matches!(item, Item::Connector { .. }) {
                continue;
            }
            let r = item.rect();
            let (dx, dy) = match mode {
                Align::Left => (u.x - r.x, 0.0),
                Align::HCenter => (u.center().x - r.center().x, 0.0),
                Align::Right => (u.right() - r.right(), 0.0),
                Align::Top => (0.0, u.y - r.y),
                Align::VCenter => (0.0, u.center().y - r.center().y),
                Align::Bottom => (0.0, u.bottom() - r.bottom()),
            };
            if let Some(it) = self.doc.board.item_mut(id) {
                it.translate(dx, dy);
            }
        }
        self.sync_group_rects();
        self.dirty = true;
    }

    /// Select every item whose center sits inside a selected frame
    /// (Miro "select all" inside a frame). Nested frames count as items.
    pub fn select_frame_contents(&mut self) {
        let frames: Vec<Rect> = self
            .selection
            .iter()
            .filter_map(|id| match self.doc.board.item(id) {
                Some(Item::Frame { rect, .. }) => Some(*rect),
                _ => None,
            })
            .collect();
        if frames.is_empty() {
            self.status = "Select a frame first".into();
            return;
        }
        let frame_ids: std::collections::HashSet<Id> =
            self.selection.iter().cloned().collect();
        let hidden = self.doc.board.collapsed_hidden();
        self.selection = self
            .doc
            .board
            .items
            .iter()
            .filter(|i| {
                !frame_ids.contains(i.id())
                    && !hidden.contains(i.id())
                    && !matches!(i, Item::Connector { .. })
                    && frames.iter().any(|f| f.contains(i.rect().center()))
            })
            .map(|i| i.id().clone())
            .collect();
        self.status = format!("{} items selected", self.selection.len());
    }

    /// Pan the camera so `id` sits at the center of the canvas and select it.
    pub fn reveal_item(&mut self, id: &Id) {
        let Some(item) = self.doc.board.item(id) else {
            return;
        };
        let c = self.doc.board.item_bounds(item).center();
        self.selection = vec![id.clone()];
        if let Some(rect) = self.canvas_rect {
            let target = rect.center();
            self.cam.off_x = target.x as f64 - rect.min.x as f64 - c.x * self.cam.zoom;
            self.cam.off_y = target.y as f64 - rect.min.y as f64 - c.y * self.cam.zoom;
        }
    }

    /// Case-insensitive substring search over every text-bearing item.
    pub fn find_matches(&self, query: &str) -> Vec<FindMatch> {
        let q = query.trim();
        if q.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let collect = |text: &str, id: &Id, field: FindField, aux: usize, out: &mut Vec<FindMatch>| {
            for (s, e) in find_ranges(text, q) {
                out.push(FindMatch {
                    id: id.clone(),
                    field,
                    aux,
                    start: s,
                    end: e,
                });
            }
        };
        for item in &self.doc.board.items {
            match item {
                Item::Sticky { id, text, .. } => collect(text, id, FindField::Sticky, 0, &mut out),
                Item::Shape { id, text, .. } => collect(text, id, FindField::Shape, 0, &mut out),
                Item::Text { id, text, .. } => collect(text, id, FindField::Text, 0, &mut out),
                Item::Frame { id, name, .. } => collect(name, id, FindField::Frame, 0, &mut out),
                Item::Group { id, name, .. } => collect(name, id, FindField::Group, 0, &mut out),
                Item::Link { id, url, label, .. } => {
                    collect(label, id, FindField::LinkLabel, 0, &mut out);
                    collect(url, id, FindField::LinkUrl, 0, &mut out);
                }
                Item::Comment {
                    id, messages, ..
                } => {
                    for (i, m) in messages.iter().enumerate() {
                        collect(&m.text, id, FindField::Comment, i, &mut out);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Replace a single match (one undo step).
    pub fn replace_match(&mut self, m: &FindMatch, replacement: &str) {
        self.checkpoint();
        self.apply_replace(m, replacement);
        self.dirty = true;
    }

    /// Replace every match of `query` in one undo step. Returns count.
    pub fn replace_all(&mut self, query: &str, replacement: &str) -> usize {
        let matches = self.find_matches(query);
        if matches.is_empty() {
            return 0;
        }
        self.checkpoint();
        // apply back-to-front so earlier byte offsets stay valid within
        // each item's text (matches are collected in ascending order)
        for m in matches.iter().rev() {
            self.apply_replace(m, replacement);
        }
        self.dirty = true;
        matches.len()
    }

    fn apply_replace(&mut self, m: &FindMatch, replacement: &str) {
        let id = m.id.clone();
        let Some(item) = self.doc.board.item_mut(&id) else {
            return;
        };
        let slot: Option<&mut String> = match (item, m.field) {
            (Item::Sticky { text, .. }, FindField::Sticky) => Some(text),
            (Item::Shape { text, .. }, FindField::Shape) => Some(text),
            (Item::Text { text, .. }, FindField::Text) => Some(text),
            (Item::Frame { name, .. }, FindField::Frame) => Some(name),
            (Item::Group { name, .. }, FindField::Group) => Some(name),
            (Item::Link { label, .. }, FindField::LinkLabel) => Some(label),
            (Item::Link { url, .. }, FindField::LinkUrl) => Some(url),
            (Item::Comment { messages, .. }, FindField::Comment) => {
                messages.get_mut(m.aux).map(|msg| &mut msg.text)
            }
            _ => None,
        };
        if let Some(text) = slot {
            if m.start <= m.end && m.end <= text.len() {
                *text = format!("{}{}{}", &text[..m.start], replacement, &text[m.end..]);
            }
        }
    }

    pub fn undo(&mut self) {
        if self.doc.undo() {
            self.dirty = true;
            self.selection.clear();
            self.active_group = None;
            self.sync_group_rects();
        }
    }

    pub fn redo(&mut self) {
        if self.doc.redo() {
            self.dirty = true;
            self.selection.clear();
            self.active_group = None;
            self.sync_group_rects();
        }
    }

    pub fn edit_cell(&mut self, table: Id, cell: Id) {
        self.selection = vec![table];
        self.active_group = None;
        self.tool = Tool::Select;
        self.open_edit(cell, EditKind::ShapeText);
        self.status.clear();
    }

    pub fn open_edit(&mut self, id: Id, kind: EditKind) {
        self.status = "Editing — Esc cancels · click away or Ctrl+Enter to finish".into();
        self.edit_text = match (&kind, self.doc.board.item(&id)) {
            (EditKind::Sticky, Some(Item::Sticky { text, .. })) => text.clone(),
            (EditKind::Text, Some(Item::Text { text, .. })) => text.clone(),
            (EditKind::FrameName, Some(Item::Frame { name, .. })) => name.clone(),
            (EditKind::ShapeText, Some(Item::Shape { text, .. })) => text.clone(),
            (EditKind::Comment, Some(Item::Comment { messages, .. })) => messages
                .last()
                .map(|m| m.text.clone())
                .unwrap_or_default(),
            _ => String::new(),
        };
        self.edit = Some(EditTarget { id, kind });
        self.edit_focused = false;
    }

    pub fn commit_edit(&mut self) {
        self.edit_focused = false;
        let Some(t) = self.edit.take() else { return };
        let text = self.edit_text.clone();

        // An empty text box renders nothing — drop it instead of leaving
        // an invisible hit-target behind. Checkpoint only when real
        // content is being deleted so undo can restore it; for a box that
        // never had text, undo simply returns to before it was created.
        if matches!(t.kind, EditKind::Text) && text.trim().is_empty() {
            let had_text = matches!(
                self.doc.board.item(&t.id),
                Some(Item::Text { text: old, .. }) if !old.trim().is_empty()
            );
            if had_text {
                self.checkpoint();
            }
            if matches!(self.doc.board.item(&t.id), Some(Item::Text { .. })) {
                self.doc.board.remove(&t.id);
                self.selection.retain(|s| s != &t.id);
                self.dirty = true;
            }
            return;
        }

        // Comment edits write into the newest message. An empty commit
        // just drops the untouched draft — the pin itself always stays
        // (focus loss from a stray click/arrows must not nuke it; delete
        // is explicit via selection).
        if matches!(t.kind, EditKind::Comment) && text.trim().is_empty() {
            if let Some(Item::Comment { messages, .. }) = self.doc.board.item_mut(&t.id) {
                if messages
                    .last()
                    .map(|m| m.text.trim().is_empty())
                    .unwrap_or(false)
                {
                    messages.pop();
                }
            }
            self.dirty = true;
            return;
        }

        // Skip the checkpoint when nothing actually changed.
        let old = match (&t.kind, self.doc.board.item(&t.id)) {
            (EditKind::Sticky, Some(Item::Sticky { text, .. })) => Some(text.clone()),
            (EditKind::Text, Some(Item::Text { text, .. })) => Some(text.clone()),
            (EditKind::FrameName, Some(Item::Frame { name, .. })) => Some(name.clone()),
            (EditKind::ShapeText, Some(Item::Shape { text, .. })) => Some(text.clone()),
            (EditKind::Comment, Some(Item::Comment { messages, .. })) => Some(
                messages
                    .last()
                    .map(|m| m.text.clone())
                    .unwrap_or_default(),
            ),
            _ => None,
        };
        let Some(old) = old else { return };
        if old == text {
            return;
        }

        self.checkpoint();
        match t.kind {
            EditKind::Sticky => {
                if let Some(Item::Sticky { text: slot, .. }) = self.doc.board.item_mut(&t.id) {
                    *slot = text;
                }
            }
            EditKind::Text => {
                if let Some(Item::Text { text: slot, .. }) = self.doc.board.item_mut(&t.id) {
                    *slot = text;
                }
            }
            EditKind::FrameName => {
                if let Some(Item::Frame { name, .. }) = self.doc.board.item_mut(&t.id) {
                    *name = text;
                }
            }
            EditKind::ShapeText => {
                if let Some(Item::Shape { text: slot, .. }) = self.doc.board.item_mut(&t.id) {
                    *slot = text;
                }
            }
            EditKind::Comment => {
                if let Some(Item::Comment { messages, .. }) =
                    self.doc.board.item_mut(&t.id)
                {
                    if let Some(m) = messages.last_mut() {
                        m.text = text;
                    } else {
                        messages.push(CommentMessage {
                            author: self.user_name.clone(),
                            text,
                            time: now_unix(),
                        });
                    }
                }
            }
        }
        self.dirty = true;
    }

    pub fn cancel_edit(&mut self) {
        self.edit_focused = false;
        if let Some(t) = self.edit.take() {
            // Analogue of the empty-commit case: escaping out of a text
            // box that has no content removes the (invisible) item.
            if matches!(t.kind, EditKind::Text)
                && matches!(
                    self.doc.board.item(&t.id),
                    Some(Item::Text { text, .. }) if text.trim().is_empty()
                )
            {
                self.doc.board.remove(&t.id);
                self.selection.retain(|s| s != &t.id);
                self.dirty = true;
            }
            // cancelling a comment edit drops an untouched draft message;
            // the pin itself is kept (explicit delete only)
            if matches!(t.kind, EditKind::Comment) {
                if let Some(Item::Comment { messages, .. }) =
                    self.doc.board.item_mut(&t.id)
                {
                    if messages
                        .last()
                        .map(|m| m.text.trim().is_empty())
                        .unwrap_or(false)
                    {
                        messages.pop();
                    }
                }
                self.dirty = true;
            }
        }
    }

    pub fn zoom_pct(&self) -> String {
        format!("{}%", (self.cam.zoom * 100.0).round() as i32)
    }

    /// Zoom so `r` (world coords) fits inside the canvas with `margin`
    /// world units of breathing room, centered — Miro's "zoom to fit".
    pub fn zoom_to_world_rect(&mut self, r: Rect, margin: f64) {
        let Some(canvas) = self.canvas_rect else {
            return;
        };
        let w = (r.w + 2.0 * margin).max(1.0);
        let h = (r.h + 2.0 * margin).max(1.0);
        let zx = canvas.width() as f64 / w;
        let zy = canvas.height() as f64 / h;
        let zoom = zx.min(zy).clamp(0.05, 8.0);
        self.cam.zoom = zoom;
        let c = r.center();
        // cam offsets are canvas-local: screen = canvas.min + world*zoom + off
        self.cam.off_x = canvas.width() as f64 / 2.0 - c.x * zoom;
        self.cam.off_y = canvas.height() as f64 / 2.0 - c.y * zoom;
    }

    /// Zoom so all visible board content fits the canvas — Miro's
    /// "zoom to fit". Collapsed-group members don't count (they're hidden).
    pub fn zoom_to_fit(&mut self) {
        let hidden = self.doc.board.collapsed_hidden();
        let mut u: Option<Rect> = None;
        for item in &self.doc.board.items {
            if hidden.contains(item.id()) {
                continue;
            }
            let b = self.doc.board.item_bounds(item);
            let pad = match item {
                Item::Connector { stroke_width, .. } => *stroke_width,
                Item::PenStroke { width, .. } => *width,
                Item::Shape { stroke_width, .. } => *stroke_width,
                _ => 12.0,
            };
            let b = Rect::new(b.x - pad, b.y - pad, b.w + 2.0 * pad, b.h + 2.0 * pad);
            if b.w <= 0.0 || b.h <= 0.0 {
                continue;
            }
            u = Some(match u {
                Some(a) => a.union(&b),
                None => b,
            });
        }
        match u {
            Some(r) => self.zoom_to_world_rect(r, 60.0),
            None => {
                self.cam.zoom = 1.0;
                self.status = "Board is empty".into();
            }
        }
    }
}
