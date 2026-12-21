use eframe::egui::{self, Key, Modifiers, Pos2};
use bolod_core::*;

use crate::paint::hit_handle;
use crate::state::*;

/// Topmost item under world point, connectors and pen strokes included.
/// `active` is the group the user has entered (double-click); members of
/// other groups are occluded and hit as their group instead.
pub fn hit_any<'a>(
    board: &'a Board,
    p: Point,
    cam: &Camera,
    active: Option<&Id>,
) -> Option<&'a Item> {
    let conn_tol = 6.0 / cam.zoom;
    let hidden = board.collapsed_hidden();
    // member id -> topmost group listing it (later groups win)
    let mut parent: std::collections::HashMap<Id, Id> = std::collections::HashMap::new();
    for item in &board.items {
        if let Item::Group { id, members, .. } = item {
            for m in members {
                parent.insert(m.clone(), id.clone());
            }
        }
    }
    for item in board.items.iter().rev() {
        // members of a collapsed group aren't there; members of any other
        // group hit as the group unless we've entered it
        if hidden.contains(item.id()) {
            continue;
        }
        if let Some(g) = parent.get(item.id()) {
            if active != Some(g) {
                continue;
            }
        }
        if let Item::Frame { name, rect, .. } = item {
            let frame = cam.to_screen_rect(*rect, Pos2::ZERO);
            let title = crate::frames::title_rect(frame, name);
            if title.width() >= 54.0 && title.contains(cam.to_screen(p, Pos2::ZERO)) {
                return Some(item);
            }
        }
        match item {
            Item::Connector { stroke_width, .. } => {
                let (a, b) = board.connector_endpoints(item);
                if let (Some(a), Some(b)) = (a, b) {
                    // hit-test the rendered cubic curve, not the chord
                    if curve_hit_t(a, b, p, conn_tol + stroke_width).is_some() {
                        return Some(item);
                    }
                }
            }
            Item::PenStroke { points, width, .. } => {
                if stroke_hit(points, *width, p, conn_tol) {
                    return Some(item);
                }
            }
            _ => {
                // display_rect shrinks a collapsed group to its chip
                let r = item.display_rect();
                // text boxes and comment pins get a little invisible
                // padding so they're easier to grab (Miro hit areas are
                // larger than the glyphs/pin itself)
                let r = if matches!(item, Item::Text { .. } | Item::Comment { .. }) {
                    let pad = 6.0 / cam.zoom;
                    Rect::new(r.x - pad, r.y - pad, r.w + 2.0 * pad, r.h + 2.0 * pad)
                } else {
                    r
                };
                if r.w > 0.0 && r.h > 0.0 && r.contains(p) {
                    return Some(item);
                }
            }
        }
    }
    None
}

/// Parameter `t` (0..=1) of the closest point on curve a→b to `p`,
/// if the curve passes within `tol` (world units) of `p`.
fn curve_hit_t(a: Point, b: Point, p: Point, tol: f64) -> Option<f64> {
    let mut best_t = 0.0f64;
    let mut best_d = f64::INFINITY;
    let mut prev = a;
    let mut prev_t = 0.0f64;
    for i in 1..=32 {
        let t = i as f64 / 32.0;
        let cur = connector_point_on_curve(a, b, t);
        let d = dist_to_segment(p, prev, cur);
        if d < tol && d < best_d {
            best_d = d;
            best_t = (prev_t + t) / 2.0;
        }
        prev = cur;
        prev_t = t;
    }
    (best_d < f64::INFINITY).then_some(best_t)
}

/// What a connector end can attach to.
struct ConnHit {
    id: Id,
    /// `Some(t)` when attaching to a point on another connector's curve.
    t: Option<f64>,
    /// Bounding rect for anchor picking (dummy when `t` is set).
    rect: Rect,
    /// Set when the target is a Shape — anchors resolve to its outline.
    shape: Option<ShapeKind>,
}

/// Topmost connector-attachable thing under a world point: either another
/// connector's curve (returns its `t`) or a connectable item's rect.
fn hit_connect_target(board: &Board, p: Point, cam: &Camera) -> Option<ConnHit> {
    let hidden = board.collapsed_hidden();
    for i in board.items.iter().rev() {
        if hidden.contains(i.id()) {
            continue;
        }
        match i {
            Item::Connector { stroke_width, .. } => {
                let (a, b) = board.connector_endpoints(i);
                if let (Some(a), Some(b)) = (a, b) {
                    let tol = 6.0 / cam.zoom + stroke_width;
                    if let Some(t) = curve_hit_t(a, b, p, tol) {
                        return Some(ConnHit {
                            id: i.id().clone(),
                            t: Some(t),
                            rect: Rect::default(),
                            shape: None,
                        });
                    }
                }
            }
            Item::PenStroke { points, width, .. } => {
                // connectors grab the stroke path itself — `t` is the
                // arc-length parameter resolved by `stroke_point_at`
                let tol = 6.0 / cam.zoom + width;
                if let Some(t) = stroke_hit_t(points, p, tol) {
                    return Some(ConnHit {
                        id: i.id().clone(),
                        t: Some(t),
                        rect: Rect::default(),
                        shape: None,
                    });
                }
            }
            _ if connectable(i) => {
                let r = i.display_rect();
                let r = if matches!(i, Item::Text { .. }) {
                    let pad = 6.0 / cam.zoom;
                    Rect::new(r.x - pad, r.y - pad, r.w + 2.0 * pad, r.h + 2.0 * pad)
                } else {
                    r
                };
                if r.w > 0.0 && r.h > 0.0 && r.contains(p) {
                    return Some(ConnHit {
                        id: i.id().clone(),
                        t: None,
                        rect: r,
                        shape: match i {
                            Item::Shape { kind, .. } => Some(*kind),
                            _ => None,
                        },
                    });
                }
            }
            _ => {}
        }
    }
    None
}

/// Build an Endpoint from a ConnHit, choosing curve-t or perimeter anchor.
fn endpoint_for(hit: ConnHit, p: Point) -> Endpoint {
    let anchor = if hit.t.is_some() {
        Anchor::N
    } else {
        match hit.shape {
            Some(kind) => best_shape_anchor(p, kind, &hit.rect),
            None => best_anchor(p, &hit.rect),
        }
    };
    Endpoint {
        item: hit.id,
        anchor,
        t: hit.t,
    }
}

/// Items a connector end may anchor to by bounds — every visible,
/// bounded item (Miro lets arrows attach to frames and groups too).
/// Connectors are handled separately via curve hits; pen strokes attach
/// to the stroke path itself (see the PenStroke arm above).
fn connectable(item: &Item) -> bool {
    matches!(
        item,
        Item::Sticky { .. }
            | Item::Shape { .. }
            | Item::Text { .. }
            | Item::Media { .. }
            | Item::Link { .. }
            | Item::Frame { .. }
            | Item::Group { .. }
    )
}

/// Handle all canvas pointer + keyboard input. `rect` is the canvas area in
/// screen coords; `origin` == rect.min.
pub fn canvas_input(ui: &egui::Ui, ctx: &egui::Context, ed: &mut Editor, rect: egui::Rect) {
    ed.canvas_rect = Some(rect);
    let origin = rect.min;
    let cam = ed.cam;
    let i = ctx.input(|i| i.clone());

    let popup = egui::Popup::is_any_open(ctx);
    // cursor feedback per tool while hovering the canvas (Miro-style)
    if ed.edit.is_none() {
        if let Some(p) = i.pointer.hover_pos() {
            if rect.contains(p) && !ed.blocked_at(p) && !ctx.is_pointer_over_area() {
                ctx.set_cursor_icon(match ed.tool {
                    _ if matches!(ed.drag, Some(Drag::Pan { .. })) => egui::CursorIcon::Grabbing,
                    _ if i.key_down(Key::Space) => egui::CursorIcon::Grab,
                    Tool::Hand => egui::CursorIcon::Grab,
                    Tool::Select => egui::CursorIcon::Default,
                    Tool::Text => egui::CursorIcon::Text,
                    _ => egui::CursorIcon::Crosshair,
                });
            }
        }
    }

    // ---- scroll: pan or zoom ----
    let scroll = i.smooth_scroll_delta;
    let pinch = i.zoom_delta_2d(); // Vec2::ONE when not pinching
    let pinching = pinch != egui::Vec2::splat(1.0);
    let hover_blocked = i
        .pointer
        .hover_pos()
        .map(|p| ed.blocked_at(p))
        .unwrap_or(false);
    if !hover_blocked && !ctx.is_pointer_over_area() && (scroll != egui::Vec2::ZERO || pinching) {
        if pinching || i.modifiers.ctrl || i.modifiers.command {
            if let Some(p) = i.pointer.hover_pos() {
                let factor = if pinching { i.zoom_delta() as f64 } else { (scroll.y as f64 * 0.004).exp() };
                ed.cam.zoom_at(p, origin, factor);
            }
        } else {
            ed.cam.pan_by(scroll.x as f64, scroll.y as f64);
        }
        ctx.request_repaint();
    }

    // ---- keyboard ----
    if !popup && !ctx.wants_keyboard_input() && ed.edit.is_none() {
        keyboard(ctx, ed);
    }
    // space-pan is polled each frame instead of tracked via key events —
    // a release missed while a text field had focus used to leave the
    // canvas stuck panning on every click
    ed.space_pan = !ctx.wants_keyboard_input() && ed.edit.is_none() && i.key_down(Key::Space);

    // ---- pointer ----
    let pointer = &i.pointer;
    let press_pos = if pointer.primary_pressed() {
        pointer.interact_pos().or(pointer.hover_pos())
    } else {
        None
    };
    let middle = egui::PointerButton::Middle;
    if pointer.button_pressed(middle) && ed.drag.is_none() && !hover_blocked && !ctx.is_pointer_over_area() {
        if let Some(last) = pointer.interact_pos().filter(|p| rect.contains(*p)) {
            ed.drag = Some(Drag::Pan { last });
        }
    }
    let release = pointer.primary_released()
        || (pointer.button_released(middle) && matches!(ed.drag, Some(Drag::Pan { .. })));

    // current pointer world pos (for ongoing drags)
    let cur_screen = pointer.interact_pos().or(pointer.hover_pos());

    // pointer down on canvas? (ignored while a text edit is open, and
    // while the press lands on an egui popup/menu/floating area so
    // clicking e.g. the context menu doesn't also draw on the canvas)
    if ed.edit.is_none() && ed.drag.is_none() && !ctx.is_pointer_over_area() {
        if let Some(sp) = press_pos {
            if rect.contains(sp) && !ed.blocked_at(sp) {
                pointer_down(ed, sp, i.modifiers, &i);
            }
        }
    }

    // drag in progress
    if ed.drag.is_some() {
        if let Some(sp) = cur_screen {
            pointer_move(ed, sp, &cam, i.modifiers.shift);
        }
        ctx.request_repaint();
    }

    // pointer up
    if release {
        let prev_drag = ed.drag.clone();
        pointer_up(ed);
        // Miro rule: text box width is manual, height always auto-fits
        if let Some(Drag::Resize { item, .. }) = prev_drag {
            refit_text_height(ui, ed, &item);
        }
    }

    // double click -> edit / create sticky (select tool only; other tools
    // already handle clicks themselves and would double-create items)
    let resp = ui.interact(rect, ui.id().with("canvas"), egui::Sense::click());
    if resp.clicked() && ed.tool == Tool::Select && !i.modifiers.any() {
        if let Some(sp) = resp.interact_pointer_pos().filter(|p| !ed.blocked_at(*p)) {
            let world = ed.cam.to_world(sp, origin);
            if let Some((table, cell)) = table_cell_at(ed, world) {
                if ed.edit.as_ref().is_none_or(|t| t.id != cell) {
                    ed.commit_edit();
                    ed.edit_cell(table, cell);
                }
            }
        }
    }
    if ed.edit.is_none() && ed.tool == Tool::Select && resp.double_clicked() {
        if let Some(sp) = resp.interact_pointer_pos() {
            if !ed.blocked_at(sp) {
                double_click(ed, sp, origin);
            }
        }
    }
    // capture the right-click target once, at click time — the menu must
    // keep acting on that item even if the pointer moves afterwards
    if i.pointer.secondary_clicked() {
        let sp = i.pointer.interact_pos().or(i.pointer.latest_pos());
        let on_canvas = sp
            .map(|s| rect.contains(s) && !ed.blocked_at(s) && !ctx.is_pointer_over_area())
            .unwrap_or(false);
        if on_canvas && ed.edit.is_some() {
            // while a text edit is open, don't retarget the menu at items
            ed.menu_item = None;
        } else if on_canvas {
            if let Some(s) = sp {
                let w = world_of(ed, s, origin);
                ed.menu_item = hit_any(&ed.doc.board, w, &ed.cam, ed.active_group.as_ref())
                    .map(|it| it.id().clone());
            }
            if let Some(id) = ed.menu_item.clone() {
                if !ed.selection.contains(&id) {
                    ed.selection = vec![id];
                }
            }
        }
    }
    resp.context_menu(|ui| context_menu(ui, ed));

}

/// Right-click menu: item actions when clicking an item, canvas actions on empty space.
fn context_menu(ui: &mut egui::Ui, ed: &mut Editor) {
    ui.set_min_width(192.0);
    ui.spacing_mut().interact_size.y = 30.0;
    ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
    ui.spacing_mut().item_spacing.y = 3.0;
    if ed.menu_item.is_some() {
        crate::section_label(ui, false, "Selection");
        if ui.button("Copy").clicked() {
            crate::clipboard::copy(ui.ctx(), ed, false);
            ui.close();
        }
        if ui.button("Cut").clicked() {
            crate::clipboard::copy(ui.ctx(), ed, true);
            ui.close();
        }
    }
    if ed.menu_item.is_some() {
        let link_url = ed
            .menu_item
            .as_ref()
            .and_then(|id| match ed.doc.board.item(id) {
                Some(Item::Link { url, .. }) => Some(url.clone()),
                _ => None,
            });
        if let Some(url) = link_url {
            if ui.button("Open Link").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                ui.close();
            }
        }
        if ui.button("Create frame").clicked() {
            ed.create_frame_from_selection();
            ui.close();
        }
        let has_frame = ed
            .selection
            .iter()
            .any(|id| matches!(ed.doc.board.item(id), Some(Item::Frame { .. })));
        if has_frame && ui.button("Select contents").clicked() {
            ed.select_frame_contents();
            ui.close();
        }
        let groupable = ed
            .selection
            .iter()
            .filter(|id| {
                matches!(
                    ed.doc.board.item(id),
                    Some(i) if !matches!(i, Item::Connector { .. })
                )
            })
            .count()
            >= 2;
        if groupable {
            if ui.button("Group").clicked() {
                ed.group_selection();
                ui.close();
            }
        }
        if ed
            .selection
            .iter()
            .any(|id| matches!(ed.doc.board.item(id), Some(Item::Group { .. })))
        {
            if ui.button("Ungroup").clicked() {
                ed.ungroup_selection();
                ui.close();
            }
            let all_collapsed = ed.selection.iter().all(|id| {
                matches!(
                    ed.doc.board.item(id),
                    Some(Item::Group {
                        collapsed: true,
                        ..
                    })
                )
            });
            if ui
                .button(if all_collapsed {
                    "Expand group"
                } else {
                    "Collapse group"
                })
                .clicked()
            {
                ed.toggle_group_collapse();
                ui.close();
            }
        }
        if ui.button("Duplicate").clicked() {
            ed.duplicate_selection();
            ui.close();
        }
        if ui.button(egui::RichText::new("Delete").color(egui::Color32::from_rgb(198, 47, 73))).clicked() {
            ed.delete_selection();
            ui.close();
        }
        ui.separator();
        if ui.button("Bring to Front").clicked() {
            ed.bring_to_front();
            ui.close();
        }
        if ui.button("Bring Forward").clicked() {
            ed.z_step(true);
            ui.close();
        }
        if ui.button("Send Backward").clicked() {
            ed.z_step(false);
            ui.close();
        }
        if ui.button("Send to Back").clicked() {
            ed.send_to_back();
            ui.close();
        }
    } else {
        crate::section_label(ui, false, "Canvas");
        ui.separator();
        if ui.button("Paste").clicked() {
            crate::clipboard::paste(ed);
            ui.close();
        }
        if ui.button("Select All").clicked() {
            ed.selection = ed.doc.board.items.iter().map(|i| i.id().clone()).collect();
            ui.close();
        }
        if ui.button("Zoom to fit").clicked() {
            ed.zoom_to_fit();
            ui.close();
        }
        if ui.button("Zoom to 100%").clicked() {
            let z = ed.cam.zoom;
            if z > 0.0 {
                if let Some(rect) = ed.canvas_rect {
                    let c = rect.center();
                    let origin = rect.min;
                    ed.cam.zoom_at(c, origin, 1.0 / z);
                }
            }
            ui.close();
        }
    }
}

fn world_of(ed: &Editor, s: Pos2, origin: Pos2) -> Point {
    ed.cam.to_world(s, origin)
}

fn pointer_down(ed: &mut Editor, sp: Pos2, mods: Modifiers, _i: &egui::InputState) {
    // clicking anywhere on the canvas sends the chat bubble as a text item
    if ed.chat.is_some() {
        commit_chat(ed);
    }
    let origin = ed.canvas_origin();
    let world = world_of(ed, sp, origin);
    let cam = ed.cam;

    if ed.space_pan {
        ed.drag = Some(Drag::Pan { last: sp });
        return;
    }

    match ed.tool {
        Tool::Hand => {
            ed.drag = Some(Drag::Pan { last: sp });
        }
        Tool::Select => {
            // resize handle? (groups and comments size themselves —
            // no handles)
            if !mods.shift {
                if ed.selection.len() == 1 {
                    let id = ed.selection[0].clone();
                    let r = ed.doc.board.item(&id).and_then(|it| match it {
                        Item::Connector { .. }
                        | Item::PenStroke { .. }
                        | Item::Group { .. }
                        | Item::Comment { .. } => None,
                        _ => Some(cam.to_screen_rect(it.rect(), origin)),
                    });
                    if let Some(sr) = r {
                        if let Some(h) = hit_handle(sr, sp) {
                            let world_rect = ed.doc.board.item(&id).unwrap().rect();
                            ed.drag = Some(Drag::Resize {
                                item: id,
                                handle: h,
                                orig: world_rect,
                                moved: false,
                            });
                            return;
                        }
                    }
                    // selected connector: drag an endpoint handle to reconnect
                    if matches!(ed.doc.board.item(&id), Some(Item::Connector { .. })) {
                        if let Some(item) = ed.doc.board.item(&id) {
                            let (a, b) = ed.doc.board.connector_endpoints(item);
                            const R: f32 = 9.0;
                            let end = [a, b].iter().enumerate().find_map(|(i, p)| {
                                p.map(|pt| cam.to_screen(pt, origin))
                                    .filter(|s| (sp - *s).length() <= R)
                                    .map(|_| i)
                            });
                            if let Some(end) = end {
                                ed.drag = Some(Drag::ConnectorEnd {
                                    id,
                                    end,
                                    current: world,
                                });
                                return;
                            }
                        }
                    }
                }
            }
            let hit_id = {
                let b = &ed.doc.board;
                hit_any(b, world, &cam, ed.active_group.as_ref()).map(|i| i.id().clone())
            };
            // entering/leaving a group: the click only keeps us "inside"
            // when it lands on a member of the active group — the group
            // box itself, empty canvas, or anything outside exits
            if let Some(ag) = ed.active_group.clone() {
                let inside = hit_id
                    .as_ref()
                    .and_then(|id| ed.doc.board.group_parent(id))
                    .as_ref()
                    == Some(&ag);
                if !inside {
                    ed.active_group = None;
                }
            }
            if let Some(id) = hit_id {
                let already = ed.selection.contains(&id);
                if mods.shift {
                    if already {
                        ed.selection.retain(|x| x != &id);
                    } else {
                        ed.selection.push(id);
                    }
                    return; // shift-click only adjusts selection
                }
                if !already {
                    ed.selection = vec![id];
                }
                let move_ids = ed.move_set();
                let orig: Vec<(Id, Item)> = move_ids
                    .iter()
                    .filter_map(|id| ed.doc.board.item(id).map(|i| (id.clone(), i.clone())))
                    .collect();
                // a connector-only selection has nothing to move — don't
                // start a drag that would only push an empty undo step
                if !orig.is_empty() {
                    ed.drag = Some(Drag::Move {
                        start: world,
                        orig,
                        moved: false,
                    });
                }
            } else {
                if !mods.shift {
                    ed.selection.clear();
                }
                ed.drag = Some(Drag::Marquee {
                    start: world,
                    current: world,
                    additive: mods.shift,
                });
            }
        }
        Tool::Sticky => {
            ed.drag = Some(Drag::PendingSticky {
                start: world,
                current: world,
            });
        }
        Tool::Rect | Tool::Ellipse | Tool::Diamond | Tool::Triangle => {
            let kind = match ed.tool {
                Tool::Rect => ShapeKind::Rect,
                Tool::Ellipse => ShapeKind::Ellipse,
                Tool::Diamond => ShapeKind::Diamond,
                _ => ShapeKind::Triangle,
            };
            ed.drag = Some(Drag::PendingShape {
                kind,
                start: world,
                current: world,
            });
        }
        Tool::Frame => {
            ed.drag = Some(Drag::PendingFrame {
                start: world,
                current: world,
            });
        }
        Tool::Text => {
            // clicking existing text/sticky selects and edits it (Miro);
            // empty canvas spawns a new auto-sizing text box
            let hit = hit_any(&ed.doc.board, world, &cam, ed.active_group.as_ref())
                .map(|i| (i.id().clone(), i.clone()));
            match hit {
                Some((id, Item::Text { .. })) => {
                    ed.selection = vec![id.clone()];
                    ed.open_edit(id, EditKind::Text);
                }
                Some((id, Item::Sticky { .. })) => {
                    ed.selection = vec![id.clone()];
                    ed.open_edit(id, EditKind::Sticky);
                }
                Some((id, Item::Shape { .. })) => {
                    ed.selection = vec![id.clone()];
                    ed.open_edit(id, EditKind::ShapeText);
                }
                _ => {
                    ed.drag = Some(Drag::PendingText { pos: world });
                }
            }
        }
        Tool::Connector => {
            if let Some(h) = hit_connect_target(&ed.doc.board, world, &cam) {
                let from = endpoint_for(h, world);
                ed.drag = Some(Drag::Connector {
                    from,
                    current: world,
                });
            } else {
                ed.status = "Connector: drag from one item to another".into();
            }
        }
        Tool::Pen => {
            ed.drag = Some(Drag::Pen {
                points: vec![world],
                widths: vec![ed.pen_width],
            });
        }
        Tool::Eraser => {
            // Miro precision eraser: stays active until another tool is
            // picked; erasing happens live during the drag
            ed.drag = Some(Drag::Eraser {
                pos: sp,
                checkpointed: false,
            });
        }
        Tool::Emoji => {
            ed.drop_emoji(world);
        }
        Tool::Comment => {
            // Miro comment: drop a pin and start typing the first message
            ed.checkpoint();
            let id = new_id();
            let author = ed.user_name.clone();
            ed.doc.board.add(Item::Comment {
                id: id.clone(),
                rect: Rect::new(world.x - 14.0, world.y - 14.0, 28.0, 28.0),
                author: author.clone(),
                messages: vec![CommentMessage {
                    author,
                    text: String::new(),
                    time: now_unix(),
                }],
                resolved: false,
            });
            ed.selection = vec![id.clone()];
            ed.open_edit(id, EditKind::Comment);
            ed.dirty = true;
        }
    }
}

fn pointer_move(ed: &mut Editor, sp: Pos2, cam: &Camera, shift: bool) {
    let origin = ed.canvas_origin();
    let world = cam.to_world(sp, origin);
    ed.snap_lines.clear();
    match ed.drag.clone() {
        Some(Drag::Pan { last }) => {
            let d = sp - last;
            ed.cam.pan_by(d.x as f64, d.y as f64);
            ed.drag = Some(Drag::Pan { last: sp });
        }
        Some(Drag::Move { start, orig, moved }) => {
            let mut dx = world.x - start.x;
            let mut dy = world.y - start.y;
            let now_moved = moved || dx.abs() > 0.5 || dy.abs() > 0.5;
            if now_moved {
                // checkpoint once, before the first actual mutation, so a
                // plain click doesn't leave a no-op undo step
                if !moved {
                    ed.checkpoint();
                }
                // Miro alignment guides: snap the moving union to nearby
                // item edges/centers and show the guide lines
                let (sx, sy, lines) = compute_snap(ed, &orig, dx, dy, cam);
                dx += sx;
                dy += sy;
                ed.snap_lines = lines;
                let items: Vec<Item> = orig
                    .iter()
                    .map(|(_, it)| {
                        let mut c = it.clone();
                        c.translate(dx, dy);
                        c
                    })
                    .collect();
                for it in &items {
                    if let Some(pos) = ed.doc.board.items.iter().position(|x| x.id() == it.id()) {
                        ed.doc.board.items[pos] = it.clone();
                    }
                }
                ed.dirty = true;
            }
            // a member dragged inside its group leaves the group's stored
            // bbox stale until release — keep the outline live
            ed.sync_group_rects();
            ed.drag = Some(Drag::Move {
                start,
                orig,
                moved: now_moved,
            });
        }
        Some(Drag::Marquee {
            start, additive, ..
        }) => {
            ed.drag = Some(Drag::Marquee {
                start,
                current: world,
                additive,
            });
        }
        Some(Drag::Resize {
            item, handle, orig, ..
        }) => {
            apply_resize(ed, &item, handle, orig, world);
        }
        Some(Drag::PendingShape { kind, start, .. }) => {
            ed.drag = Some(Drag::PendingShape {
                kind,
                start,
                current: world,
            });
        }
        Some(Drag::PendingSticky { start, .. }) => {
            ed.drag = Some(Drag::PendingSticky {
                start,
                current: world,
            });
        }
        Some(Drag::PendingFrame { start, .. }) => {
            ed.drag = Some(Drag::PendingFrame {
                start,
                current: crate::frames::constrain(start, world, ed.frame_ratio),
            });
        }
        Some(Drag::PendingText { .. }) => {}
        Some(Drag::Connector { from, .. }) => {
            let mut cur = world;
            if shift {
                // Miro: Shift constrains a new connector to horizontal,
                // vertical, or 45° diagonals from its start anchor
                if let Some(a) = ed.doc.board.endpoint_point(&from) {
                    cur = snap_to_45(a, cur);
                }
            }
            ed.drag = Some(Drag::Connector { from, current: cur });
        }
        Some(Drag::ConnectorEnd { id, end, .. }) => {
            ed.drag = Some(Drag::ConnectorEnd {
                id,
                end,
                current: world,
            });
        }
        Some(Drag::Pen { points, widths }) => {
            let mut w = world;
            if shift {
                // Miro: Shift draws a straight ray from the stroke start,
                // snapped to 15° increments
                w = snap_ray(points[0], w, std::f64::consts::PI / 12.0);
            }
            if shift {
                // Recompute the whole ray so changing angle never leaves a kink.
                let first = points[0];
                let points = if first.x == w.x && first.y == w.y { vec![first] } else { vec![first, w] };
                ed.drag = Some(Drag::Pen { widths: vec![ed.pen_width; points.len()], points });
                return;
            }
            let min_dist = 1.5 / cam.zoom;
            if let Some(last) = points.last() {
                let d = ((w.x - last.x).powi(2) + (w.y - last.y).powi(2)).sqrt();
                if d >= min_dist {
                    // Miro's pen is a uniform-width stroke — no pressure
                    // or speed taper (stylus pressure isn't supported).
                    // Widths stay parallel to points so a future
                    // pressure-sensitive brush needs no format change.
                    let mut pts = points.clone();
                    let mut ws = widths.clone();
                    pts.push(w);
                    ws.push(ed.pen_width);
                    ed.drag = Some(Drag::Pen {
                        points: pts,
                        widths: ws,
                    });
                }
            }
        }
        Some(Drag::Eraser { checkpointed, pos }) => {
            let cp = erase_at(ed, cam.to_world(pos, origin), world, cam, checkpointed);
            ed.drag = Some(Drag::Eraser {
                pos: sp,
                checkpointed: cp,
            });
        }
        None => {}
    }
}

/// Snap `p` onto the ray from `origin` through `p`, with the ray's angle
/// rounded to the nearest `step` radians — Miro's Shift straight-line.
fn snap_ray(origin: Point, p: Point, step: f64) -> Point {
    let dx = p.x - origin.x;
    let dy = p.y - origin.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-6 {
        return p;
    }
    let a = (dy.atan2(dx) / step).round() * step;
    Point::new(origin.x + a.cos() * len, origin.y + a.sin() * len)
}

/// Snap `p` to the nearest horizontal / vertical / 45° diagonal ray from
/// `origin`, keeping its projected distance — Miro's Shift connector.
fn snap_to_45(origin: Point, p: Point) -> Point {
    let dx = p.x - origin.x;
    let dy = p.y - origin.y;
    if dx.abs() < 1e-6 && dy.abs() < 1e-6 {
        return p;
    }
    let step = std::f64::consts::FRAC_PI_4;
    let a = (dy.atan2(dx) / step).round() * step;
    let (ca, sa) = (a.cos(), a.sin());
    // project (dx, dy) onto the snapped direction so the end keeps its reach
    let t = dx * ca + dy * sa;
    Point::new(origin.x + ca * t, origin.y + sa * t)
}

/// Precision eraser (Miro): removes the parts of every pen stroke within
/// the chosen screen radius of `world`. Covered points are cut out and
/// each stroke splits into contiguous runs (the longest keeps the
/// original id so connector endpoints survive); a fully covered stroke
/// is deleted. Checkpoints lazily on the first real change; returns the
/// updated `checkpointed` flag.
fn erase_at(ed: &mut Editor, previous: Point, world: Point, cam: &Camera, checkpointed: bool) -> bool {
    let r = ed.eraser_radius / cam.zoom.max(0.01);
    let hidden = ed.doc.board.collapsed_hidden();
    let mut edits: Vec<(usize, Vec<Item>)> = Vec::new();
    for (idx, item) in ed.doc.board.items.iter().enumerate() {
        if hidden.contains(item.id()) {
            continue;
        }
        let Item::PenStroke {
            id,
            points,
            widths,
            color,
            width,
            opacity,
        } = item
        else {
            continue;
        };
        if points.is_empty() {
            continue;
        }
        let reach = r + width / 2.0;
        // quick reject on the stroke's bounding box
        let (mut x0, mut y0, mut x1, mut y1) =
            (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in points {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        if world.x.max(previous.x) < x0 - reach
            || world.x.min(previous.x) > x1 + reach
            || world.y.max(previous.y) < y0 - reach
            || world.y.min(previous.y) > y1 + reach
        {
            continue;
        }
        // Subdivide sparse segments only when erasing. This lets an eraser
        // split a two-point straight line without changing untouched strokes.
        let mut samples = vec![points[0]];
        let mut weights = vec![widths.first().copied().unwrap_or(*width)];
        for (i, pair) in points.windows(2).enumerate() {
            let [a, b] = [pair[0], pair[1]];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let steps = ((dx.hypot(dy) / reach).ceil() as usize).clamp(1, 4096);
            let wa = widths.get(i).copied().unwrap_or(*width);
            let wb = widths.get(i + 1).copied().unwrap_or(*width);
            for n in 1..=steps {
                let t = n as f64 / steps as f64;
                samples.push(Point::new(a.x + t * dx, a.y + t * dy));
                weights.push(wa + t * (wb - wa));
            }
        }
        let points = &samples;
        let widths = &weights;
        // partition point indices into kept runs (erase covered points)
        let mut runs: Vec<Vec<usize>> = Vec::new();
        let mut cur: Vec<usize> = Vec::new();
        let mut hit = false;
        for (i, p) in points.iter().enumerate() {
            let d = dist_to_segment(*p, previous, world);
            if d <= reach {
                hit = true;
                if !cur.is_empty() {
                    runs.push(std::mem::take(&mut cur));
                }
            } else {
                cur.push(i);
            }
        }
        if !cur.is_empty() {
            runs.push(cur);
        }
        if !hit {
            continue;
        }
        if runs.is_empty() {
            edits.push((idx, Vec::new())); // whole stroke erased
            continue;
        }
        // the longest surviving run keeps the original id
        let keep = runs
            .iter()
            .enumerate()
            .max_by_key(|(_, r)| r.len())
            .map(|(i, _)| i)
            .unwrap_or(0);
        let mut repl = Vec::with_capacity(runs.len());
        for (ri, run) in runs.iter().enumerate() {
            let pts: Vec<Point> = run.iter().map(|&i| points[i]).collect();
            let wds: Vec<f64> = if widths.len() == points.len() {
                run.iter().map(|&i| widths[i]).collect()
            } else {
                Vec::new()
            };
            repl.push(Item::PenStroke {
                id: if ri == keep {
                    id.clone()
                } else {
                    new_id()
                },
                points: pts,
                widths: wds,
                color: color.clone(),
                width: *width,
                opacity: *opacity,
            });
        }
        edits.push((idx, repl));
    }
    if edits.is_empty() {
        return checkpointed;
    }
    if !checkpointed {
        ed.checkpoint();
    }
    // splice replacements back-to-front so earlier indices stay valid
    for (idx, repl) in edits.into_iter().rev() {
        ed.doc.board.items.splice(idx..idx + 1, repl);
    }
    ed.dirty = true;
    true
}

/// Alignment-guide snapping for a move drag (Miro): the union of the
/// moving items snaps to the nearest edge/center of any stationary item
/// within ~6 screen px. Returns the extra (dx, dy) correction and the
/// guide lines to draw, in world coords.
fn compute_snap(
    ed: &Editor,
    orig: &[(Id, Item)],
    dx: f64,
    dy: f64,
    cam: &Camera,
) -> (f64, f64, Vec<SnapLine>) {
    let tol = 6.0 / cam.zoom.max(0.05);
    let moving: std::collections::HashSet<&Id> = orig.iter().map(|(id, _)| id).collect();
    let mut mu: Option<Rect> = None;
    for (_, it) in orig {
        let r = it.display_rect().translated(dx, dy);
        if r.w <= 0.0 && r.h <= 0.0 {
            continue;
        }
        mu = Some(match mu {
            Some(u) => u.union(&r),
            None => r,
        });
    }
    let Some(mu) = mu else {
        return (0.0, 0.0, Vec::new());
    };
    let hidden = ed.doc.board.collapsed_hidden();
    let mut best_x: Option<(f64, f64)> = None; // (adjustment, guide coord)
    let mut best_y: Option<(f64, f64)> = None;
    for item in &ed.doc.board.items {
        if moving.contains(item.id()) || hidden.contains(item.id()) {
            continue;
        }
        if matches!(item, Item::Connector { .. }) {
            continue;
        }
        let r = item.display_rect();
        if r.w <= 0.0 || r.h <= 0.0 {
            continue;
        }
        for mf in [mu.x, mu.center().x, mu.right()] {
            for sf in [r.x, r.center().x, r.right()] {
                let d = sf - mf;
                if d.abs() <= tol
                    && best_x.map_or(true, |(bd, _)| d.abs() < bd.abs())
                {
                    best_x = Some((d, sf));
                }
            }
        }
        for mf in [mu.y, mu.center().y, mu.bottom()] {
            for sf in [r.y, r.center().y, r.bottom()] {
                let d = sf - mf;
                if d.abs() <= tol
                    && best_y.map_or(true, |(bd, _)| d.abs() < bd.abs())
                {
                    best_y = Some((d, sf));
                }
            }
        }
    }
    let mut lines = Vec::new();
    let (mut ax, mut ay) = (0.0, 0.0);
    if let Some((d, g)) = best_x {
        ax = d;
        lines.push(SnapLine::V(g));
    }
    if let Some((d, g)) = best_y {
        ay = d;
        lines.push(SnapLine::H(g));
    }
    (ax, ay, lines)
}

/// Turn the ephemeral chat bubble into a real text item on the canvas.
fn commit_chat(ed: &mut Editor) {
    let Some(chat) = ed.chat.take() else {
        return;
    };
    let text = chat.text.trim().to_string();
    if text.is_empty() {
        return;
    }
    ed.checkpoint();
    let fs = 22.0;
    let lines = text.lines().count().max(1) as f64;
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
    let w = (longest * fs * 0.55 + 36.0).min(600.0);
    let h = lines * fs * 1.35 + 20.0;
    ed.doc.board.add(Item::Text {
        id: new_id(),
        rect: Rect::new(chat.pos.x - w / 2.0, chat.pos.y - h / 2.0, w, h),
        text,
        font_size: fs,
        color: "#1c1917".into(),
        font_family: "handwriting".into(),
    });
    ed.dirty = true;
    ed.status = "Message added".into();
}

fn apply_resize(ed: &mut Editor, id: &Id, handle: usize, orig: Rect, cur: Point) {
    let frame_ratio = match ed.doc.board.item(id) {
        Some(Item::Frame { ratio, .. }) => *ratio,
        _ => None,
    };
    let anchor = match handle {
        0 => Point::new(orig.x, orig.y),
        1 => Point::new(orig.center().x, orig.y),
        2 => Point::new(orig.right(), orig.y),
        3 => Point::new(orig.right(), orig.center().y),
        4 => Point::new(orig.right(), orig.bottom()),
        5 => Point::new(orig.center().x, orig.bottom()),
        6 => Point::new(orig.x, orig.bottom()),
        _ => Point::new(orig.x, orig.center().y),
    };
    let dx = cur.x - anchor.x;
    let dy = cur.y - anchor.y;
    let mut r = orig;
    if matches!(handle, 0 | 6 | 7) {
        r.x = orig.x + dx;
        r.w = orig.w - dx;
    }
    if matches!(handle, 2 | 3 | 4) {
        r.w = orig.w + dx;
    }
    if matches!(handle, 0 | 1 | 2) {
        r.y = orig.y + dy;
        r.h = orig.h - dy;
    }
    if matches!(handle, 4 | 5 | 6) {
        r.h = orig.h + dy;
    }
    if r.w < MIN_SIZE_APP {
        if matches!(handle, 0 | 6 | 7) {
            r.x = orig.right() - MIN_SIZE_APP;
        }
        r.w = MIN_SIZE_APP;
    }
    if r.h < MIN_SIZE_APP {
        if matches!(handle, 0 | 1 | 2) {
            r.y = orig.bottom() - MIN_SIZE_APP;
        }
        r.h = MIN_SIZE_APP;
    }
    // Frames with a fixed ratio keep it on every handle: derive the lagging
    // dimension from the dominant axis, then re-anchor so the same edge or
    // corner stays fixed (Miro ratio frames).
    if let Some(ratio) = frame_ratio.filter(|r| *r > 0.0) {
        let sx = r.w / orig.w.max(1.0);
        let sy = r.h / orig.h.max(1.0);
        let h = if (sx - 1.0).abs() >= (sy - 1.0).abs() { r.w / ratio } else { r.h };
        let h = h.max(MIN_SIZE_APP).max(MIN_SIZE_APP / ratio);
        let w = h * ratio;
        let (cx, cy) = (orig.center().x, orig.center().y);
        let (x, y) = match handle {
            0 => (orig.right() - w, orig.bottom() - h),
            1 => (cx - w / 2.0, orig.bottom() - h),
            2 => (orig.x, orig.bottom() - h),
            3 => (orig.x, cy - h / 2.0),
            4 => (orig.x, orig.y),
            5 => (cx - w / 2.0, orig.y),
            6 => (orig.right() - w, orig.y),
            _ => (orig.right() - w, cy - h / 2.0),
        };
        r = Rect::new(x, y, w, h);
    }
    // checkpoint lazily on first real change (same rule as Drag::Move)
    if r != orig {
        if matches!(&ed.drag, Some(Drag::Resize { moved: false, .. })) {
            ed.checkpoint();
        }
        if let Some(Drag::Resize { moved, .. }) = &mut ed.drag {
            *moved = true;
        }
    }
    let id2 = id.clone();
    if let Some(item) = ed.doc.board.item_mut(&id2) {
        match item {
            Item::Sticky { rect, .. }
            | Item::Shape { rect, .. }
            | Item::Text { rect, .. }
            | Item::Frame { rect, .. }
            | Item::Media { rect, .. }
            | Item::Link { rect, .. } => *rect = r,
            _ => {}
        }
    }
    ed.sync_group_rects();
    ed.dirty = true;
}

/// After a manual resize, recompute a text item's height from its wrapped
/// content (width stays whatever the user dragged it to).
pub(crate) fn refit_text_height(ui: &egui::Ui, ed: &mut Editor, id: &Id) {
    let Some(item) = ed.doc.board.item(id).cloned() else {
        return;
    };
    let Item::Text {
        rect,
        text,
        font_size,
        color,
        font_family,
        ..
    } = item
    else {
        return;
    };
    let zoom = ed.cam.zoom.max(0.01);
    let font = if font_family == "handwriting" {
        egui::FontId::new(
            (font_size * zoom) as f32,
            egui::FontFamily::Name("handwriting".into()),
        )
    } else {
        egui::FontId::proportional((font_size * zoom) as f32)
    };
    // must match the wrap width used when painting (rect minus 8px padding)
    let wrap_w = (rect.w * zoom - 8.0).max(1.0) as f32;
    let galley = ui
        .painter()
        .layout(text, font, hex_to_color(&color), wrap_w);
    let h = (galley.size().y as f64 / zoom).max(font_size * 1.3) + font_size * 0.28;
    if let Some(Item::Text { rect: r, .. }) = ed.doc.board.item_mut(id) {
        r.h = h.max(1.0);
    }
    ed.dirty = true;
}

fn hex_to_color(hex: &str) -> egui::Color32 {
    egui::Color32::from_hex(hex).unwrap_or(egui::Color32::WHITE)
}

// A click places a centered default. Ignore accidental, nearly flat drags.
fn placement_rect(r: Rect, zoom: f64, width: f64, height: f64, minimum: f64) -> Option<Rect> {
    if r.w.max(r.h) * zoom <= 4.0 {
        Some(Rect::new(r.x - width * 0.5, r.y - height * 0.5, width, height))
    } else {
        (r.w >= minimum && r.h >= minimum).then_some(r)
    }
}

fn pointer_up(ed: &mut Editor) {
    let origin = ed.canvas_origin();
    let cam = ed.cam;
    let Some(drag) = ed.drag.take() else { return };
    match drag {
        Drag::Marquee {
            start,
            current,
            additive,
        } => {
            let r = Rect::new(
                start.x.min(current.x),
                start.y.min(current.y),
                (current.x - start.x).abs(),
                (current.y - start.y).abs(),
            );
            let hidden = ed.doc.board.collapsed_hidden();
            let active = ed.active_group.clone();
            let hits: Vec<Id> = ed
                .doc
                .board
                .items
                .iter()
                // hidden members can't be swept up; members of a group
                // select as the group unless we've entered it
                .filter(|i| {
                    !hidden.contains(i.id())
                        && match ed.doc.board.group_parent(i.id()) {
                            Some(g) => active.as_ref() == Some(&g),
                            None => true,
                        }
                })
                .filter(|i| r.intersects(&ed.doc.board.item_bounds(i)))
                .map(|i| i.id().clone())
                .collect();
            if additive {
                for h in hits {
                    if !ed.selection.contains(&h) {
                        ed.selection.push(h);
                    }
                }
            } else {
                ed.selection = hits;
            }
        }
        Drag::PendingShape {
            kind,
            start,
            current,
        } => {
            let r = Rect::new(
                start.x.min(current.x),
                start.y.min(current.y),
                (current.x - start.x).abs(),
                (current.y - start.y).abs(),
            );
            if let Some(r) = placement_rect(r, cam.zoom, 160.0, 104.0, MIN_SIZE_APP) {
                ed.checkpoint();
                let id = new_id();
                ed.doc.board.add(Item::Shape {
                    id: id.clone(),
                    rect: r,
                    kind,
                    fill: ed.shape_fill.clone(),
                    stroke: ed.shape_stroke.clone(),
                    stroke_width: ed.shape_width,
                    text: String::new(),
                });
                ed.selection = vec![id];
                ed.dirty = true;
                ed.tool = Tool::Select;
            }
        }
        Drag::PendingSticky { start, current } => {
            let r = Rect::new(
                start.x.min(current.x),
                start.y.min(current.y),
                (current.x - start.x).abs(),
                (current.y - start.y).abs(),
            );
            let rect = if r.w >= MIN_SIZE_APP && r.h >= MIN_SIZE_APP {
                r
            } else {
                Rect::new(start.x, start.y, 240.0, 180.0)
            };
            ed.checkpoint();
            let id = new_id();
            ed.doc.board.add(Item::Sticky {
                id: id.clone(),
                rect,
                color: ed.sticky_color,
                custom_color: ed.sticky_custom.clone(),
                line_spacing: 1.0,
                text: String::new(),
            });
            ed.selection = vec![id.clone()];
            ed.open_edit(id, EditKind::Sticky);
            ed.dirty = true;
            ed.tool = Tool::Select;
        }
        Drag::PendingFrame { start, current } => {
            let r = Rect::new(
                start.x.min(current.x),
                start.y.min(current.y),
                (current.x - start.x).abs(),
                (current.y - start.y).abs(),
            );
            let (width, height) = crate::frames::default_size(ed.frame_ratio);
            if let Some(r) = placement_rect(r, cam.zoom, width, height, MIN_SIZE_APP * 2.0) {
                ed.checkpoint();
                let n = ed
                    .doc
                    .board
                    .items
                    .iter()
                    .filter(|i| matches!(i, Item::Frame { .. }))
                    .count()
                    + 1;
                let id = new_id();
                ed.doc.board.add(Item::Frame {
                    id: id.clone(),
                    rect: r,
                    name: format!("Frame {}", n),
                    color: ed.frame_color.clone(),
                    ratio: ed.frame_ratio,
                });
                ed.selection = vec![id.clone()];
                ed.open_edit(id, EditKind::FrameName);
                ed.dirty = true;
                ed.tool = Tool::Select;
            }
        }
        Drag::PendingText { pos } => {
            ed.checkpoint();
            let id = new_id();
            ed.doc.board.add(Item::Text {
                id: id.clone(),
                rect: Rect::new(pos.x, pos.y, 260.0, 40.0),
                text: String::new(),
                font_size: ed.text_size,
                color: ed.text_color.clone(),
                font_family: ed.text_font.clone(),
            });
            ed.selection = vec![id.clone()];
            ed.open_edit(id, EditKind::Text);
            ed.dirty = true;
            ed.tool = Tool::Select;
        }
        Drag::Connector { from, current } => {
            let hit =
                hit_connect_target(&ed.doc.board, current, &cam).filter(|h| h.id != from.item);
            if let Some(h) = hit {
                ed.checkpoint();
                let to = endpoint_for(h, current);
                let id = new_id();
                ed.doc.board.add(Item::Connector {
                    id: id.clone(),
                    from,
                    to,
                    stroke: ed.conn_color.clone(),
                    stroke_width: ed.conn_width,
                    arrow_start: ed.conn_arrow_start,
                    arrow_end: ed.conn_arrow_end,
                });
                ed.selection = vec![id];
                ed.dirty = true;
                ed.tool = Tool::Select;
            }
        }
        Drag::ConnectorEnd { id, end, current } => {
            // reattach this end to whatever connectable item is under the cursor
            let other = ed.doc.board.item(&id).and_then(|it| match it {
                Item::Connector { from, to, .. } => Some(if end == 0 {
                    to.item.clone()
                } else {
                    from.item.clone()
                }),
                _ => None,
            });
            let hit = hit_connect_target(&ed.doc.board, current, &cam)
                .filter(|h| Some(&h.id) != other.as_ref() && h.id != id);
            if let Some(h) = hit {
                let ep = endpoint_for(h, current);
                ed.checkpoint();
                if let Some(Item::Connector { from, to, .. }) = ed.doc.board.item_mut(&id) {
                    let slot = if end == 0 { from } else { to };
                    *slot = ep;
                }
                ed.dirty = true;
            }
        }
        Drag::Pen { points, widths, .. } => {
            // Miro: a plain click leaves a pen dot; anything longer is a
            // stroke. Either way the brush tool stays active so you can
            // keep drawing, and the finished mark isn't selected.
            ed.checkpoint();
            let id = new_id();
            ed.doc.board.add(Item::PenStroke {
                id,
                points,
                widths,
                color: ed.pen_color.clone(),
                width: ed.pen_width,
                opacity: ed.pen_opacity,
            });
            ed.dirty = true;
        }
        Drag::Move { .. }
        | Drag::Resize { .. }
        | Drag::Pan { .. }
        | Drag::Eraser { .. } => {}
    }
    ed.sync_group_rects();
    ed.snap_lines.clear();
    let _ = origin;
}

fn table_cell_at(ed: &Editor, world: Point) -> Option<(Id, Id)> {
    let board = &ed.doc.board;
    let Item::Group { id, table: true, collapsed: false, members, .. } =
        hit_any(board, world, &ed.cam, None)? else { return None };
    let cell = members.iter().find(|m| {
        matches!(board.item(m), Some(Item::Shape { rect, .. }) if rect.contains(world))
    })?;
    Some((id.clone(), cell.clone()))
}

fn double_click(ed: &mut Editor, sp: Pos2, origin: Pos2) {
    let world = ed.cam.to_world(sp, origin);
    let hit = hit_any(&ed.doc.board, world, &ed.cam, ed.active_group.as_ref())
        .map(|i| (i.id().clone(), i.clone()));
    match hit {
        Some((id, item)) => match item {
            Item::Group { collapsed, .. } => {
                ed.selection = vec![id.clone()];
                if collapsed {
                    // collapsed chip: double-click expands it
                    ed.checkpoint();
                    if let Some(Item::Group {
                        collapsed: slot, ..
                    }) = ed.doc.board.item_mut(&id)
                    {
                        *slot = false;
                    }
                    ed.dirty = true;
                    ed.status = "Group expanded".into();
                } else {
                    // enter the group so members become clickable
                    ed.active_group = Some(id.clone());
                    ed.status = "Inside group — click out or press Esc to exit".into();
                }
            }
            Item::Sticky { .. } => {
                ed.selection = vec![id.clone()];
                ed.open_edit(id, EditKind::Sticky);
            }
            Item::Text { .. } => {
                ed.selection = vec![id.clone()];
                ed.open_edit(id, EditKind::Text);
            }
            Item::Frame { .. } => {
                ed.selection = vec![id.clone()];
                ed.open_edit(id, EditKind::FrameName);
            }
            Item::Shape { .. } => {
                ed.selection = vec![id.clone()];
                ed.open_edit(id, EditKind::ShapeText);
            }
            Item::Comment { .. } => {
                ed.selection = vec![id.clone()];
                ed.open_edit(id, EditKind::Comment);
            }
            _ => {}
        },
        None => {
            let id = new_id();
            ed.checkpoint();
            ed.doc.board.add(Item::Sticky {
                id: id.clone(),
                rect: Rect::new(world.x - 120.0, world.y - 90.0, 240.0, 180.0),
                color: ed.sticky_color,
                custom_color: ed.sticky_custom.clone(),
                line_spacing: 1.0,
                text: String::new(),
            });
            ed.selection = vec![id.clone()];
            ed.open_edit(id, EditKind::Sticky);
            ed.dirty = true;
        }
    }
}

fn keyboard(ctx: &egui::Context, ed: &mut Editor) {
    let i = ctx.input(|i| i.clone());
    let ctrl = i.modifiers.ctrl || i.modifiers.command;

    // canvas chat bubble: while open, keystrokes feed the bubble
    // (Miro "start typing on an empty canvas")
    if ed.chat.is_some() {
        for ev in &i.events {
            if let egui::Event::Text(t) = ev {
                if let Some(c) = ed.chat.as_mut() {
                    c.text.push_str(t);
                    c.born = i.time;
                }
            }
        }
        if i.key_pressed(Key::Backspace) {
            if let Some(c) = ed.chat.as_mut() {
                c.text.pop();
                c.born = i.time;
            }
        }
        if i.key_pressed(Key::Escape) {
            ed.chat = None;
            return;
        }
        if i.key_pressed(Key::Enter) {
            commit_chat(ed);
            return;
        }
        if let Some(c) = &ed.chat {
            if i.time - c.born > 15.0 {
                ed.chat = None;
            }
        }
        return;
    }

    if ctrl {
        if i.key_pressed(Key::F) {
            ed.find_open = !ed.find_open;
            return;
        }
        if i.key_pressed(Key::Z) {
            if i.modifiers.shift {
                ed.redo();
            } else {
                ed.undo();
            }
            return;
        }
        if i.key_pressed(Key::Y) {
            ed.redo();
            return;
        }
        if i.key_pressed(Key::A) {
            ed.selection = ed
                .doc
                .board
                .items
                .iter()
                .map(|it| it.id().clone())
                .collect();
            return;
        }
        if i.key_pressed(Key::D) {
            ed.duplicate_selection();
            return;
        }
        if i.key_pressed(Key::G) {
            if i.modifiers.shift {
                ed.ungroup_selection();
            } else {
                ed.group_selection();
            }
            return;
        }
        if i.key_pressed(Key::C) {
            crate::clipboard::copy(ctx, ed, false);
            return;
        }
        if i.key_pressed(Key::X) {
            crate::clipboard::copy(ctx, ed, true);
            return;
        }
        if i.key_pressed(Key::V) {
            crate::clipboard::paste(ed);
            return;
        }
        if i.key_pressed(Key::CloseBracket) {
            ed.z_step(true);
            return;
        }
        if i.key_pressed(Key::OpenBracket) {
            ed.z_step(false);
            return;
        }
        if i.key_pressed(Key::Equals) || i.key_pressed(Key::Plus) {
            zoom_center(ctx, ed, 1.2);
            return;
        }
        if i.key_pressed(Key::Minus) {
            zoom_center(ctx, ed, 1.0 / 1.2);
            return;
        }
        if i.key_pressed(Key::Num0) {
            ed.zoom_to_fit();
            return;
        }
        return; // swallow other ctrl combos
    }

    if i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace) {
        ed.delete_selection();
        return;
    }
    if i.key_pressed(Key::Escape) {
        if ed.find_open { return; }
        ed.tool = Tool::Select;
        ed.drag = None;
        ed.edit = None;
        ed.selection.clear();
        ed.active_group = None;
        return;
    }
    if i.key_pressed(Key::ArrowUp)
        || i.key_pressed(Key::ArrowDown)
        || i.key_pressed(Key::ArrowLeft)
        || i.key_pressed(Key::ArrowRight)
    {
        let ids = ed.move_set();
        if ids.is_empty() {
            return;
        }
        let step = if i.modifiers.shift { 10.0 } else { 1.0 };
        let (dx, dy) = if i.key_pressed(Key::ArrowUp) {
            (0.0, -step)
        } else if i.key_pressed(Key::ArrowDown) {
            (0.0, step)
        } else if i.key_pressed(Key::ArrowLeft) {
            (-step, 0.0)
        } else {
            (step, 0.0)
        };
        ed.checkpoint();
        for id in &ids {
            if let Some(item) = ed.doc.board.item_mut(id) {
                item.translate(dx, dy);
            }
        }
        ed.dirty = true;
        return;
    }

    // start a canvas chat bubble: typing on empty canvas with the select
    // tool. Single chars that double as tool hotkeys keep their shortcut
    // meaning — the bubble starts on any other character (or IME text).
    if ed.tool == Tool::Select
        && ed.drag.is_none()
        && !(i.modifiers.ctrl || i.modifiers.mac_cmd || i.modifiers.alt)
    {
        for ev in &i.events {
            let egui::Event::Text(t) = ev else {
                continue;
            };
            let hotkey = t.chars().count() == 1
                && Tool::ALL
                    .iter()
                    .any(|tool| tool.key_char().eq_ignore_ascii_case(t));
            if hotkey {
                break;
            }
            if let Some(sp) = i.pointer.hover_pos() {
                if let Some(rect) = ed.canvas_rect {
                    if rect.contains(sp) && !ed.blocked_at(sp) {
                        let w = world_of(ed, sp, rect.min);
                        if hit_any(&ed.doc.board, w, &ed.cam, ed.active_group.as_ref())
                            .is_none()
                        {
                            ed.chat = Some(ChatBubble {
                                pos: w,
                                text: t.clone(),
                                born: i.time,
                            });
                        }
                    }
                }
            }
            break;
        }
    }

    // tool shortcuts — Miro's mapping (P pen, E eraser, T text, N sticky,
    // L connector, C comment; diamond keeps D, triangle has none)
    for t in Tool::ALL {
        if tool_key_pressed(t, &i) {
            ed.tool = t;
            break;
        }
    }
}

fn tool_key_pressed(t: Tool, i: &egui::InputState) -> bool {
    match t {
        Tool::Select => i.key_pressed(Key::V),
        Tool::Hand => i.key_pressed(Key::H),
        Tool::Sticky => i.key_pressed(Key::N),
        Tool::Rect => i.key_pressed(Key::R),
        Tool::Ellipse => i.key_pressed(Key::O),
        Tool::Diamond => i.key_pressed(Key::D),
        Tool::Triangle => false,
        Tool::Text => i.key_pressed(Key::T),
        Tool::Connector => i.key_pressed(Key::L),
        Tool::Pen => i.key_pressed(Key::P),
        Tool::Eraser => i.key_pressed(Key::E),
        Tool::Frame => i.key_pressed(Key::F),
        Tool::Comment => i.key_pressed(Key::C),
        Tool::Emoji => i.key_pressed(Key::M),
    }
}

fn zoom_center(ctx: &egui::Context, ed: &mut Editor, factor: f64) {
    // zoom around canvas center: approximate via screen center of primary viewport
    if let Some(rect) = ed.canvas_rect() {
        let c = rect.center();
        let origin = rect.min;
        ed.cam.zoom_at(c, origin, factor);
    } else {
        ed.cam.zoom = (ed.cam.zoom * factor).clamp(0.05, 8.0);
    }
    let _ = ctx;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_creates_shapes_and_frames_with_one_undo() {
        for tool in [Tool::Rect, Tool::Ellipse, Tool::Diamond, Tool::Triangle, Tool::Frame] {
            let mut ed = Editor::new();
            ed.tool = tool;
            pointer_down(&mut ed, egui::pos2(400.0, 280.0), Modifiers::default(), &Default::default());
            pointer_up(&mut ed);
            assert_eq!(ed.doc.board.items.len(), 1);
            assert_eq!(ed.selection.len(), 1);
            assert_eq!(ed.tool, Tool::Select);
            ed.cancel_edit();
            ed.undo();
            assert!(ed.doc.board.items.is_empty());
        }
    }

    #[test]
    fn fast_eraser_splits_straight_ink_and_undo_restores_it() {
        let mut ed = Editor::new();
        let cam = ed.cam;
        ed.drag = Some(Drag::Pen { points: vec![Point::new(0.0, 0.0)], widths: vec![2.0] });
        pointer_move(&mut ed, egui::pos2(80.0, 80.0), &cam, true);
        pointer_move(&mut ed, egui::pos2(200.0, 0.0), &cam, true);
        pointer_up(&mut ed);
        assert!(erase_at(&mut ed, Point::new(100.0, -50.0), Point::new(100.0, 50.0), &cam, false));
        assert_eq!(ed.doc.board.items.len(), 2);
        ed.undo();
        let [Item::PenStroke { points, .. }] = ed.doc.board.items.as_slice() else { panic!() };
        assert_eq!(points.len(), 2);
        assert!(points.iter().all(|p| p.y.abs() < 0.01));
    }

    #[test]
    fn frame_preset_and_title_survive_zoom() {
        let mut ed = Editor::new();
        ed.frame_ratio = Some(9.0 / 16.0);
        ed.cam.zoom = 1.75;
        let start = Point::new(100.0, 120.0);
        ed.drag = Some(Drag::PendingFrame { start, current: start });
        pointer_up(&mut ed);
        let [Item::Frame { id, rect, ratio, name, .. }] = ed.doc.board.items.as_slice() else { panic!() };
        assert_eq!(*ratio, ed.frame_ratio);
        assert_eq!(rect.w / rect.h, 9.0 / 16.0);
        let title = crate::frames::title_rect(ed.cam.to_screen_rect(*rect, Pos2::ZERO), name);
        let point = ed.cam.to_world(title.center(), Pos2::ZERO);
        assert!(!rect.contains(point));
        assert_eq!(hit_any(&ed.doc.board, point, &ed.cam, None).map(Item::id), Some(id));
    }

    #[test]
    fn drag_preserves_bounds_and_ignores_flat_accidents() {
        let r = Rect::new(4.0, 8.0, 140.0, 60.0);
        let placed = placement_rect(r, 1.0, 200.0, 120.0, 10.0).unwrap();
        assert_eq!((placed.x, placed.y, placed.w, placed.h), (4.0, 8.0, 140.0, 60.0));
        assert!(placement_rect(Rect::new(0.0, 0.0, 0.0, 120.0), 1.0, 200.0, 120.0, 10.0).is_none());
    }
}
