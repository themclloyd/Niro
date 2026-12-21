use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub type Id = String;

pub fn new_id() -> Id {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn center(&self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.right() && self.right() > o.x && self.y < o.bottom() && self.bottom() > o.y
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(
            x,
            y,
            self.right().max(o.right()) - x,
            self.bottom().max(o.bottom()) - y,
        )
    }
    pub fn translated(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn normalized(&self) -> Rect {
        let (x, w) = if self.w < 0.0 {
            (self.right(), -self.w)
        } else {
            (self.x, self.w)
        };
        let (y, h) = if self.h < 0.0 {
            (self.bottom(), -self.h)
        } else {
            (self.y, self.h)
        };
        Rect::new(x, y, w, h)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Rect,
    Ellipse,
    Diamond,
    Triangle,
    /// Round shape — generic circle / BPMN event base.
    Circle,
    /// BPMN start event: thin single ring.
    StartEvent,
    /// BPMN end event: double ring.
    EndEvent,
    /// BPMN exclusive (XOR) gateway: diamond with an X.
    ExclusiveGateway,
    /// BPMN parallel gateway: diamond with a +.
    ParallelGateway,
    /// BPMN user task: rect with a person glyph.
    UserTask,
    /// BPMN service task: rect with a gear glyph.
    ServiceTask,
}

impl ShapeKind {
    /// The geometric family a kind belongs to — used for connector
    /// anchors and hit geometry. BPMN tasks behave like rects, events
    /// like ellipses, gateways like diamonds.
    pub fn base_kind(self) -> ShapeKind {
        match self {
            ShapeKind::Circle | ShapeKind::StartEvent | ShapeKind::EndEvent => ShapeKind::Ellipse,
            ShapeKind::ExclusiveGateway | ShapeKind::ParallelGateway => ShapeKind::Diamond,
            ShapeKind::UserTask | ShapeKind::ServiceTask => ShapeKind::Rect,
            k => k,
        }
    }

    /// Display name for menus and inspectors.
    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Rect => "Rectangle",
            ShapeKind::Ellipse => "Ellipse",
            ShapeKind::Diamond => "Diamond",
            ShapeKind::Triangle => "Triangle",
            ShapeKind::Circle => "Circle",
            ShapeKind::StartEvent => "Start event",
            ShapeKind::EndEvent => "End event",
            ShapeKind::ExclusiveGateway => "Exclusive gateway",
            ShapeKind::ParallelGateway => "Parallel gateway",
            ShapeKind::UserTask => "User task",
            ShapeKind::ServiceTask => "Service task",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StickyColor {
    Yellow,
    Green,
    Blue,
    Pink,
    Purple,
    Orange,
    Teal,
    Lime,
}

impl StickyColor {
    pub const ALL: [StickyColor; 8] = [
        StickyColor::Yellow,
        StickyColor::Green,
        StickyColor::Blue,
        StickyColor::Pink,
        StickyColor::Purple,
        StickyColor::Orange,
        StickyColor::Teal,
        StickyColor::Lime,
    ];
    pub fn hex(self) -> &'static str {
        match self {
            StickyColor::Yellow => "#fef08a",
            StickyColor::Green => "#bbf7d0",
            StickyColor::Blue => "#bfdbfe",
            StickyColor::Pink => "#fbcfe8",
            StickyColor::Purple => "#ddd6fe",
            StickyColor::Orange => "#fed7aa",
            StickyColor::Teal => "#99f6e4",
            StickyColor::Lime => "#d9f99d",
        }
    }
    pub fn border_hex(self) -> &'static str {
        match self {
            StickyColor::Yellow => "#fbbf24",
            StickyColor::Green => "#4ade80",
            StickyColor::Blue => "#60a5fa",
            StickyColor::Pink => "#f472b6",
            StickyColor::Purple => "#a78bfa",
            StickyColor::Orange => "#fb923c",
            StickyColor::Teal => "#2dd4bf",
            StickyColor::Lime => "#a3e635",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Anchor {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Anchor {
    pub const ALL: [Anchor; 8] = [
        Anchor::N,
        Anchor::NE,
        Anchor::E,
        Anchor::SE,
        Anchor::S,
        Anchor::SW,
        Anchor::W,
        Anchor::NW,
    ];

    /// Resolve an anchor to a point on the perimeter of `r` (inset by `pad`).
    pub fn point_on(self, r: &Rect) -> Point {
        let pad = 0.0;
        let (l, t, rr, b) = (r.x + pad, r.y + pad, r.right() - pad, r.bottom() - pad);
        let (cx, cy) = (r.center().x, r.center().y);
        match self {
            Anchor::N => Point::new(cx, t),
            Anchor::NE => Point::new(rr, t),
            Anchor::E => Point::new(rr, cy),
            Anchor::SE => Point::new(rr, b),
            Anchor::S => Point::new(cx, b),
            Anchor::SW => Point::new(l, b),
            Anchor::W => Point::new(l, cy),
            Anchor::NW => Point::new(l, t),
        }
    }

    /// Resolve an anchor to a point on the *outline* of a shape of `kind`
    /// inscribed in `r`. Rect anchors sit on the bounding box as before;
    /// ellipse, diamond and triangle anchors land on the real outline so
    /// connector endpoints don't float on invisible bounding-box corners.
    pub fn point_on_shape(self, kind: ShapeKind, r: &Rect) -> Point {
        if kind == ShapeKind::Rect || r.w <= 0.0 || r.h <= 0.0 {
            return self.point_on(r);
        }
        let c = r.center();
        let corner = self.point_on(r);
        let d = Point::new(corner.x - c.x, corner.y - c.y);
        // BPMN kinds resolve anchors through their base geometry
        let kind = kind.base_kind();
        match kind {
            ShapeKind::Ellipse => {
                let rx = (r.w / 2.0).max(1e-9);
                let ry = (r.h / 2.0).max(1e-9);
                let k = ((d.x / rx).powi(2) + (d.y / ry).powi(2)).sqrt();
                if k < 1e-12 {
                    Point::new(c.x, r.y)
                } else {
                    Point::new(c.x + d.x / k, c.y + d.y / k)
                }
            }
            ShapeKind::Diamond => {
                let rx = (r.w / 2.0).max(1e-9);
                let ry = (r.h / 2.0).max(1e-9);
                let den = d.x.abs() / rx + d.y.abs() / ry;
                if den < 1e-12 {
                    Point::new(c.x, r.y)
                } else {
                    let s = 1.0 / den;
                    Point::new(c.x + d.x * s, c.y + d.y * s)
                }
            }
            ShapeKind::Triangle => {
                // vertices match paint.rs: apex top-center, base = bottom edge
                let apex = Point::new(c.x, r.y);
                let br = Point::new(r.right(), r.bottom());
                let bl = Point::new(r.x, r.bottom());
                let verts = [apex, br, bl];
                let g = Point::new(
                    (apex.x + br.x + bl.x) / 3.0,
                    (apex.y + br.y + bl.y) / 3.0,
                );
                // ray g + t*d exits the triangle through exactly one edge
                let mut best_t = f64::INFINITY;
                let mut best_p = apex;
                for i in 0..3 {
                    let e0 = verts[i];
                    let e1 = verts[(i + 1) % 3];
                    let ex = e1.x - e0.x;
                    let ey = e1.y - e0.y;
                    let bx = e0.x - g.x;
                    let by = e0.y - g.y;
                    let det = ex * d.y - ey * d.x;
                    if det.abs() < 1e-12 {
                        continue;
                    }
                    let t = (ex * by - ey * bx) / det;
                    let s = (d.x * by - d.y * bx) / det;
                    if t > 1e-9 && s >= -1e-9 && s <= 1.0 + 1e-9 && t < best_t {
                        best_t = t;
                        best_p = Point::new(g.x + t * d.x, g.y + t * d.y);
                    }
                }
                if best_t.is_finite() {
                    best_p
                } else {
                    apex
                }
            }
            _ => self.point_on(r),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Endpoint {
    pub item: Id,
    pub anchor: Anchor,
    /// When `item` is itself a Connector, `t` (0.0..=1.0) is the parameter
    /// along its curve where this end attaches — this is what allows
    /// connector-to-connector "branch" junctions. For PenStroke items `t`
    /// is the arc-length parameter along the stroke (see `stroke_hit_t`).
    #[serde(default)]
    pub t: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Sticky {
        id: Id,
        rect: Rect,
        color: StickyColor,
        /// Custom hex fill (Miro custom sticky colors). Overrides `color`
        /// for rendering when present.
        #[serde(default)]
        custom_color: Option<String>,
        /// Line spacing multiplier for wrapped text (1.0 = default).
        #[serde(default = "default_line_spacing")]
        line_spacing: f64,
        text: String,
    },
    Shape {
        id: Id,
        rect: Rect,
        kind: ShapeKind,
        fill: Option<String>,
        stroke: String,
        stroke_width: f64,
        #[serde(default)]
        text: String,
    },
    Text {
        id: Id,
        rect: Rect,
        text: String,
        font_size: f64,
        color: String,
        #[serde(default)]
        font_family: String,
    },
    Connector {
        id: Id,
        from: Endpoint,
        to: Endpoint,
        stroke: String,
        stroke_width: f64,
        arrow_start: bool,
        arrow_end: bool,
    },
    PenStroke {
        id: Id,
        points: Vec<Point>,
        color: String,
        /// Nominal (max) stroke width in world units — also the fallback
        /// for hit-testing and for strokes saved before brush support.
        width: f64,
        /// Per-point widths parallel to `points`. Empty on uniform pen
        /// strokes and old boards; highlighter strokes keep uniform
        /// width too — translucency lives in `opacity`.
        #[serde(default)]
        widths: Vec<f64>,
        /// Stroke opacity 0.0..=1.0 — 1.0 for pen, ~0.35 for highlighter.
        #[serde(default = "default_opacity")]
        opacity: f64,
    },
    Frame {
        id: Id,
        rect: Rect,
        name: String,
        color: String,
        /// Preferred width/height ratio (e.g. 16/9). `None` = free resize.
        #[serde(default)]
        ratio: Option<f64>,
    },
    Media {
        id: Id,
        rect: Rect,
        mime: String,
        name: String,
        #[serde(with = "base64_bytes")]
        data: Arc<[u8]>,
    },
    Link {
        id: Id,
        rect: Rect,
        url: String,
        label: String,
    },
    /// A named container that nests other items into one clickable unit
    /// (Miro "group"). Members stay regular items in `Board::items`;
    /// membership is explicit via `members`. `rect` is the members'
    /// bounding box (plus `GROUP_PAD`), kept in sync by the editor.
    /// When `collapsed`, members are hidden and the group renders as a
    /// compact chip — the "save space" option.
    Group {
        id: Id,
        rect: Rect,
        name: String,
        #[serde(default)]
        collapsed: bool,
        #[serde(default)]
        table: bool,
        members: Vec<Id>,
    },
    /// A comment pin anchored at a canvas point (Miro comments). `rect`
    /// is the small circular pin; `messages` is the thread, oldest first.
    Comment {
        id: Id,
        rect: Rect,
        /// Display name of the comment's author.
        author: String,
        #[serde(default)]
        messages: Vec<CommentMessage>,
        #[serde(default)]
        resolved: bool,
    },
}

/// One entry in a comment thread.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommentMessage {
    pub author: String,
    pub text: String,
    /// Unix seconds when the message was posted.
    #[serde(default)]
    pub time: u64,
}

pub fn default_line_spacing() -> f64 {
    1.0
}

pub fn default_opacity() -> f64 {
    1.0
}

/// Footprint of a collapsed group's chip, in world units.
pub const GROUP_CHIP_W: f64 = 230.0;
pub const GROUP_CHIP_H: f64 = 48.0;
/// Padding around a group's member bounds.
pub const GROUP_PAD: f64 = 10.0;

mod base64_bytes {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use serde::{Deserialize, Deserializer, Serializer};
    use std::sync::Arc;

    pub fn serialize<S: Serializer>(value: &Arc<[u8]>, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(value))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Arc<[u8]>, D::Error> {
        let encoded = String::deserialize(deserializer)?;
        STANDARD
            .decode(encoded)
            .map(Arc::from)
            .map_err(serde::de::Error::custom)
    }
}

impl Item {
    pub fn id(&self) -> &Id {
        match self {
            Item::Sticky { id, .. }
            | Item::Shape { id, .. }
            | Item::Text { id, .. }
            | Item::Connector { id, .. }
            | Item::PenStroke { id, .. }
            | Item::Frame { id, .. }
            | Item::Media { id, .. }
            | Item::Link { id, .. }
            | Item::Group { id, .. }
            | Item::Comment { id, .. } => id,
        }
    }

    pub fn id_mut(&mut self) -> &mut Id {
        match self {
            Item::Sticky { id, .. }
            | Item::Shape { id, .. }
            | Item::Text { id, .. }
            | Item::Connector { id, .. }
            | Item::PenStroke { id, .. }
            | Item::Frame { id, .. }
            | Item::Media { id, .. }
            | Item::Link { id, .. }
            | Item::Group { id, .. }
            | Item::Comment { id, .. } => id,
        }
    }

    pub fn rect(&self) -> Rect {
        match self {
            Item::Sticky { rect, .. }
            | Item::Shape { rect, .. }
            | Item::Text { rect, .. }
            | Item::Frame { rect, .. }
            | Item::Media { rect, .. }
            | Item::Link { rect, .. }
            | Item::Group { rect, .. }
            | Item::Comment { rect, .. } => *rect,
            Item::Connector { .. } => Rect::default(),
            Item::PenStroke { points, .. } => {
                if points.is_empty() {
                    return Rect::default();
                }
                let mut r = Rect::new(points[0].x, points[0].y, 0.0, 0.0);
                for p in points {
                    r = r.union(&Rect::new(p.x, p.y, 0.0, 0.0));
                }
                r
            }
        }
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        match self {
            Item::Sticky { rect, .. }
            | Item::Shape { rect, .. }
            | Item::Text { rect, .. }
            | Item::Frame { rect, .. }
            | Item::Media { rect, .. }
            | Item::Link { rect, .. }
            | Item::Group { rect, .. }
            | Item::Comment { rect, .. } => {
                *rect = rect.translated(dx, dy);
            }
            Item::PenStroke { points, .. } => {
                for p in points {
                    p.x += dx;
                    p.y += dy;
                }
            }
            Item::Connector { .. } => {}
        }
    }

    /// Rect used for hit-testing and selection chrome. A collapsed group
    /// shrinks to a chip anchored at its bbox origin — members keep their
    /// world positions and reappear on expand.
    pub fn display_rect(&self) -> Rect {
        match self {
            Item::Group {
                rect,
                collapsed: true,
                ..
            } => Rect::new(rect.x, rect.y, GROUP_CHIP_W, GROUP_CHIP_H),
            _ => self.rect(),
        }
    }

    /// Whether this item can be contained by a frame. Only connectors are
    /// excluded — frames themselves nest (a frame inside a frame moves with
    /// its parent, like Miro).
    pub fn participates_in_frames(&self) -> bool {
        !matches!(self, Item::Connector { .. })
    }

    /// Fill color for a sticky — a custom hex overrides the palette enum.
    pub fn sticky_fill(&self) -> &str {
        match self {
            Item::Sticky {
                custom_color: Some(c),
                ..
            } => c.as_str(),
            Item::Sticky { color, .. } => color.hex(),
            _ => "",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Board {
    pub id: Id,
    pub name: String,
    /// Z-order: earlier items are below later items.
    pub items: Vec<Item>,
}

impl Board {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            items: Vec::new(),
        }
    }

    pub fn item(&self, id: &Id) -> Option<&Item> {
        self.items.iter().find(|i| i.id() == id)
    }
    pub fn item_mut(&mut self, id: &Id) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id() == id)
    }
    pub fn remove(&mut self, id: &Id) -> Option<Item> {
        let pos = self.items.iter().position(|i| i.id() == id)?;
        Some(self.items.remove(pos))
    }
    pub fn add(&mut self, item: Item) {
        let is_frame = matches!(item, Item::Frame { .. });
        self.items.push(item);
        // Frames always render behind board objects (Miro rule). Adding a
        // frame re-normalizes so it lands on top of the frame stack but
        // below every other item — a frame at the end of the vec would
        // shadow the items inside it during hit-testing.
        if is_frame {
            self.frames_on_bottom();
        }
    }

    /// Stable-partition so all frames sit below all other items. Used after
    /// z-order operations and when loading older boards.
    pub fn frames_on_bottom(&mut self) {
        self.items
            .sort_by_key(|i| usize::from(!matches!(i, Item::Frame { .. })));
    }

    /// Hit test: returns the topmost item under `p`, skipping connectors
    /// unless `include_connectors` (they need a wider hit path check anyway).
    pub fn hit_test(&self, p: Point) -> Option<&Item> {
        for item in self.items.iter().rev() {
            match item {
                Item::Connector { .. } => {}
                Item::PenStroke { points, width, .. } => {
                    if stroke_hit(points, *width, p, 6.0) {
                        return Some(item);
                    }
                }
                _ => {
                    let r = item.rect();
                    if r.w > 0.0 && r.h > 0.0 && r.contains(p) {
                        return Some(item);
                    }
                }
            }
        }
        None
    }

    pub fn hit_test_connector(&self, p: Point, tol: f64) -> Option<&Item> {
        for item in self.items.iter().rev() {
            if let Item::Connector { .. } = item {
                let (a, b) = self.connector_endpoints(item);
                if let (Some(a), Some(b)) = (a, b) {
                    if dist_to_segment(p, a, b) < tol + item.stroke_width() {
                        return Some(item);
                    }
                }
            }
        }
        None
    }

    /// Resolve connector endpoints to world points. Endpoints attached to
    /// other connectors resolve to a point on that connector's curve.
    pub fn connector_endpoints(&self, conn: &Item) -> (Option<Point>, Option<Point>) {
        self.connector_endpoints_d(conn, 0)
    }

    /// Resolve a single endpoint to a world point.
    pub fn endpoint_point(&self, ep: &Endpoint) -> Option<Point> {
        self.resolve_endpoint_d(ep, 0)
    }

    fn connector_endpoints_d(&self, conn: &Item, depth: u8) -> (Option<Point>, Option<Point>) {
        if let Item::Connector { from, to, .. } = conn {
            (
                self.resolve_endpoint_d(from, depth),
                self.resolve_endpoint_d(to, depth),
            )
        } else {
            (None, None)
        }
    }

    fn resolve_endpoint_d(&self, ep: &Endpoint, depth: u8) -> Option<Point> {
        let item = self.item(&ep.item)?;
        if matches!(item, Item::Connector { .. }) {
            if depth >= 8 {
                return None; // connector cycle — refuse to recurse forever
            }
            let (a, b) = self.connector_endpoints_d(item, depth + 1);
            return match (a, b, ep.t) {
                (Some(a), Some(b), Some(t)) => Some(connector_point_on_curve(a, b, t)),
                // connector target without a curve parameter: use midpoint
                (Some(a), Some(b), None) => Some(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)),
                _ => None,
            };
        }
        // pen strokes resolve to the exact point on the line that was
        // grabbed; everything else snaps to the nearest perimeter anchor
        // of the item's visible bounds — shapes snap to their real
        // outline rather than the bounding box
        if let Item::PenStroke { points, .. } = item {
            if let Some(t) = ep.t {
                return stroke_point_at(points, t);
            }
        }
        let r = item.display_rect();
        Some(match item {
            Item::Shape { kind, .. } => ep.anchor.point_on_shape(*kind, &r),
            _ => ep.anchor.point_on(&r),
        })
    }

    /// Bounding box for hit-testing/marquee. Connectors have no rect of
    /// their own, so use the bbox of their resolved endpoints.
    pub fn item_bounds(&self, item: &Item) -> Rect {
        if matches!(item, Item::Connector { .. }) {
            let (a, b) = self.connector_endpoints(item);
            if let (Some(a), Some(b)) = (a, b) {
                let x = a.x.min(b.x);
                let y = a.y.min(b.y);
                return Rect::new(
                    x,
                    y,
                    (a.x.max(b.x) - x).max(1.0),
                    (a.y.max(b.y) - y).max(1.0),
                );
            }
            return Rect::default();
        }
        item.rect()
    }

    pub fn table_for(&self, cell: &Id) -> Option<(&Id, &[Id])> {
        self.items.iter().find_map(|item| match item {
            Item::Group { table: true, id, members, .. } if members.contains(cell) =>
                Some((id, members.as_slice())),
            _ => None,
        })
    }

    /// The topmost group that directly lists `item_id` as a member, if any.
    pub fn group_parent(&self, item_id: &Id) -> Option<Id> {
        let mut parent = None;
        for item in &self.items {
            if let Item::Group { id, members, .. } = item {
                if members.iter().any(|m| m == item_id) {
                    parent = Some(id.clone());
                }
            }
        }
        parent
    }

    /// All descendant member ids of a group — transitive, includes nested
    /// group ids themselves, excludes the group.
    pub fn group_members(&self, group_id: &Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut stack: Vec<Id> = match self.item(group_id) {
            Some(Item::Group { members, .. }) => members.clone(),
            _ => return out,
        };
        while let Some(id) = stack.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            out.push(id.clone());
            if let Some(Item::Group { members, .. }) = self.item(&id) {
                stack.extend(members.iter().cloned());
            }
        }
        out
    }

    /// Ids hidden because they belong to a collapsed group. Transitive —
    /// collapsing an outer group hides nested groups and their members.
    pub fn collapsed_hidden(&self) -> std::collections::HashSet<Id> {
        let mut hidden = std::collections::HashSet::new();
        let mut stack: Vec<Id> = self
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Group {
                    collapsed: true,
                    members,
                    ..
                } => Some(members.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        while let Some(id) = stack.pop() {
            if !hidden.insert(id.clone()) {
                continue;
            }
            if let Some(Item::Group { members, .. }) = self.item(&id) {
                stack.extend(members.iter().cloned());
            }
        }
        hidden
    }

    /// Frames containing the item's center.
    pub fn frames_containing(&self, item_id: &Id) -> Vec<&Item> {
        let Some(item) = self.item(item_id) else {
            return Vec::new();
        };
        if !item.participates_in_frames() {
            return Vec::new();
        }
        let c = item.rect().center();
        self.items
            .iter()
            .filter(|i| {
                i.id() != item_id
                    && matches!(i, Item::Frame { .. })
                    && i.rect().contains(c)
            })
            .collect()
    }
}

impl Item {
    fn stroke_width(&self) -> f64 {
        match self {
            Item::Connector { stroke_width, .. } => *stroke_width,
            Item::PenStroke { width, .. } => *width,
            Item::Shape { stroke_width, .. } => *stroke_width,
            _ => 1.0,
        }
    }
}

pub fn dist_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let len2 = abx * abx + aby * aby;
    if len2 == 0.0 {
        return ((p.x - a.x).powi(2) + (p.y - a.y).powi(2)).sqrt();
    }
    let t = (((p.x - a.x) * abx + (p.y - a.y) * aby) / len2).clamp(0.0, 1.0);
    let cx = a.x + t * abx;
    let cy = a.y + t * aby;
    ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt()
}

/// Catmull-Rom smoothing of a freehand stroke: returns a denser point
/// list that still passes through every input point. Rendering and
/// hit-testing go through this so pen strokes look hand-drawn rather
/// than polygonal.
pub fn smooth_stroke_points(points: &[Point]) -> Vec<Point> {
    const SUB: usize = 6;
    if points.len() < 3 {
        return points.to_vec();
    }
    let n = points.len();
    let mut out = Vec::with_capacity(n * SUB);
    out.push(points[0]);
    for i in 0..n - 1 {
        let p0 = if i == 0 { points[0] } else { points[i - 1] };
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = if i + 2 < n { points[i + 2] } else { points[n - 1] };
        for s in 1..=SUB {
            out.push(catmull_rom(p0, p1, p2, p3, s as f64 / SUB as f64));
        }
    }
    out
}

/// Like `smooth_stroke_points` but carries a per-point scalar (brush
/// width) through the same subdivision, lerped along each segment.
/// Returns `(point, weight)` pairs; falls back to the raw pairs when
/// the weights don't line up with the points.
pub fn smooth_stroke_weighted(points: &[Point], weights: &[f64]) -> Vec<(Point, f64)> {
    const SUB: usize = 6;
    if points.len() < 3 || weights.len() != points.len() {
        return points
            .iter()
            .enumerate()
            .map(|(i, p)| (*p, weights.get(i).copied().unwrap_or(0.0)))
            .collect();
    }
    let n = points.len();
    let mut out = Vec::with_capacity(n * SUB);
    out.push((points[0], weights[0]));
    for i in 0..n - 1 {
        let p0 = if i == 0 { points[0] } else { points[i - 1] };
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = if i + 2 < n { points[i + 2] } else { points[n - 1] };
        for s in 1..=SUB {
            let t = s as f64 / SUB as f64;
            out.push((
                catmull_rom(p0, p1, p2, p3, t),
                weights[i] + (weights[i + 1] - weights[i]) * t,
            ));
        }
    }
    out
}

fn catmull_rom(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let t2 = t * t;
    let t3 = t2 * t;
    let f = |a: f64, b: f64, c: f64, d: f64| {
        0.5 * ((2.0 * b)
            + (-a + c) * t
            + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
            + (-a + 3.0 * b - 3.0 * c + d) * t3)
    };
    Point::new(
        f(p0.x, p1.x, p2.x, p3.x),
        f(p0.y, p1.y, p2.y, p3.y),
    )
}

/// Arc-length parameter `t` (0..=1) of the point on a stroke's polyline
/// closest to `p`, if it passes within `tol` (world units, measured to
/// the centerline). Lets connectors grab a pen stroke anywhere along it.
pub fn stroke_hit_t(points: &[Point], p: Point, tol: f64) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    let mut total = 0.0;
    let mut cum = Vec::with_capacity(points.len());
    cum.push(0.0);
    for w in points.windows(2) {
        total += dist(&w[0], w[1]);
        cum.push(total);
    }
    if total <= 0.0 {
        return None;
    }
    let mut best_t = 0.0;
    let mut best_d = f64::INFINITY;
    for (i, w) in points.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let abx = b.x - a.x;
        let aby = b.y - a.y;
        let len2 = abx * abx + aby * aby;
        let s = if len2 == 0.0 {
            0.0
        } else {
            (((p.x - a.x) * abx + (p.y - a.y) * aby) / len2).clamp(0.0, 1.0)
        };
        let cx = a.x + s * abx;
        let cy = a.y + s * aby;
        let d = ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt();
        if d < tol && d < best_d {
            best_d = d;
            best_t = (cum[i] + s * (cum[i + 1] - cum[i])) / total;
        }
    }
    (best_d < f64::INFINITY).then_some(best_t)
}

/// Point at arc-length parameter `t` (0..=1) along a pen stroke's
/// polyline — the inverse of `stroke_hit_t`, used to resolve connector
/// endpoints attached to a stroke.
pub fn stroke_point_at(points: &[Point], t: f64) -> Option<Point> {
    if points.is_empty() {
        return None;
    }
    if points.len() == 1 {
        return Some(points[0]);
    }
    let mut total = 0.0;
    let mut cum = Vec::with_capacity(points.len());
    cum.push(0.0);
    for w in points.windows(2) {
        total += dist(&w[0], w[1]);
        cum.push(total);
    }
    if total <= 0.0 {
        return Some(points[0]);
    }
    let target = t.clamp(0.0, 1.0) * total;
    for (i, w) in points.windows(2).enumerate() {
        if target <= cum[i + 1] || i + 1 == points.len() - 1 {
            let seg = cum[i + 1] - cum[i];
            let s = if seg > 0.0 {
                ((target - cum[i]) / seg).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return Some(Point::new(
                w[0].x + s * (w[1].x - w[0].x),
                w[0].y + s * (w[1].y - w[0].y),
            ));
        }
    }
    points.last().copied()
}

pub fn stroke_hit(points: &[Point], width: f64, p: Point, tol: f64) -> bool {
    if points.len() < 2 {
        return points
            .first()
            .map(|q| dist(q, p) < width / 2.0 + tol)
            .unwrap_or(false);
    }
    let smooth = smooth_stroke_points(points);
    let r = width / 2.0 + tol;
    for w in smooth.windows(2) {
        if dist_to_segment(p, w[0], w[1]) < r {
            return true;
        }
    }
    false
}

fn dist(a: &Point, b: Point) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

/// Sticky-note font size scales with the note's height (Miro-style auto size).
pub fn sticky_font_size(h: f64) -> f64 {
    (h / 8.0).clamp(16.0, 56.0)
}

/// Control points of a connector's cubic curve, in world units.
/// Miro connection lines are straight, so the control points sit on the
/// a→b segment — the cubic evaluates to a straight line while keeping the
/// same curve API for hit-testing and connector-to-connector endpoints.
pub fn connector_curve_points(a: Point, b: Point) -> [Point; 4] {
    [
        a,
        Point::new(a.x + (b.x - a.x) / 3.0, a.y + (b.y - a.y) / 3.0),
        Point::new(a.x + 2.0 * (b.x - a.x) / 3.0, a.y + 2.0 * (b.y - a.y) / 3.0),
        b,
    ]
}

/// Point at parameter `t` (0.0..=1.0) along the connector curve a→b.
pub fn connector_point_on_curve(a: Point, b: Point, t: f64) -> Point {
    let c = connector_curve_points(a, b);
    let t = t.clamp(0.0, 1.0);
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    Point::new(
        w[0] * c[0].x + w[1] * c[1].x + w[2] * c[2].x + w[3] * c[3].x,
        w[0] * c[0].y + w[1] * c[1].y + w[2] * c[2].y + w[3] * c[3].y,
    )
}

/// Choose the anchor on `target`'s perimeter closest to `from` point.
pub fn best_anchor(from: Point, target: &Rect) -> Anchor {
    Anchor::ALL
        .into_iter()
        .min_by(|a, b| {
            let da = dist2(a.point_on(target), from);
            let db = dist2(b.point_on(target), from);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap()
}

/// Choose the anchor on a shape's outline closest to `from` point.
pub fn best_shape_anchor(from: Point, kind: ShapeKind, target: &Rect) -> Anchor {
    Anchor::ALL
        .into_iter()
        .min_by(|a, b| {
            let da = dist2(a.point_on_shape(kind, target), from);
            let db = dist2(b.point_on_shape(kind, target), from);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap()
}

fn dist2(a: Point, b: Point) -> f64 {
    (a.x - b.x).powi(2) + (a.y - b.y).powi(2)
}

/// Undo/redo history. Snapshots are taken once per user gesture.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct History {
    undo_stack: Vec<Board>,
    redo_stack: Vec<Board>,
    #[serde(skip_serializing, default = "default_history_limit")]
    limit: usize,
}

fn default_history_limit() -> usize {
    100
}

impl Default for History {
    fn default() -> Self {
        Self::new(default_history_limit())
    }
}

impl History {
    pub fn new(limit: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            limit,
        }
    }

    /// Record the current board state before a mutation.
    pub fn checkpoint(&mut self, board: &Board) {
        self.undo_stack.push(board.clone());
        if self.undo_stack.len() > self.limit {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// Revert one step; returns the restored board, or None if nothing to undo.
    pub fn undo(&mut self, current: &Board) -> Option<Board> {
        let prev = self.undo_stack.pop()?;
        self.redo_stack.push(current.clone());
        Some(prev)
    }

    pub fn redo(&mut self, current: &Board) -> Option<Board> {
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current.clone());
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(id: &str) -> Item {
        Item::Shape {
            id: id.into(),
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            kind: ShapeKind::Rect,
            fill: None,
            stroke: "#000".into(),
            stroke_width: 1.0,
            text: String::new(),
        }
    }

    fn group(id: &str, members: &[&str], collapsed: bool) -> Item {
        Item::Group {
            id: id.into(),
            rect: Rect::default(),
            name: id.into(),
            table: false,
            collapsed,
            members: members.iter().map(|m| m.to_string()).collect(),
        }
    }

    #[test]
    fn group_members_is_transitive() {
        let mut b = Board::new("t");
        b.add(shape("a"));
        b.add(shape("b"));
        b.add(group("inner", &["a"], false));
        b.add(group("outer", &["inner", "b"], false));
        let mut members = b.group_members(&"outer".to_string());
        members.sort();
        assert_eq!(members, vec!["a".to_string(), "b".to_string(), "inner".to_string()]);
        assert_eq!(b.group_parent(&"a".to_string()), Some("inner".to_string()));
        assert_eq!(b.group_parent(&"inner".to_string()), Some("outer".to_string()));
        assert_eq!(b.group_parent(&"b".to_string()), Some("outer".to_string()));
    }

    #[test]
    fn collapsed_group_hides_nested_members() {
        let mut b = Board::new("t");
        b.add(shape("a"));
        b.add(group("inner", &["a"], false));
        b.add(group("outer", &["inner"], true));
        let hidden = b.collapsed_hidden();
        assert!(hidden.contains(&"a".to_string()));
        assert!(hidden.contains(&"inner".to_string()));
        // expanded inner alone hides only its own members
        let mut b2 = Board::new("t");
        b2.add(shape("a"));
        b2.add(group("inner", &["a"], true));
        b2.add(group("outer", &["inner"], false));
        let hidden2 = b2.collapsed_hidden();
        assert!(hidden2.contains(&"a".to_string()));
        assert!(!hidden2.contains(&"inner".to_string()));
    }

    #[test]
    fn shape_anchors_land_on_outline_not_bbox() {
        let r = Rect::new(0.0, 0.0, 100.0, 100.0);
        let approx = |a: f64, b: f64| (a - b).abs() < 1e-6;

        // ellipse NE: on the ellipse, not the (100, 0) bbox corner
        let p = Anchor::NE.point_on_shape(ShapeKind::Ellipse, &r);
        assert!(approx(((p.x - 50.0) / 50.0).powi(2) + ((p.y - 50.0) / 50.0).powi(2), 1.0));
        assert!(approx(p.x, 50.0 + 50.0 / 2f64.sqrt()));
        assert!(approx(p.y, 50.0 - 50.0 / 2f64.sqrt()));

        // diamond NE: on the edge x/50 + |y-50|/50 = 1
        let p = Anchor::NE.point_on_shape(ShapeKind::Diamond, &r);
        assert!(approx((p.x - 50.0).abs() / 50.0 + (p.y - 50.0).abs() / 50.0, 1.0));
        assert!(approx(p.x, 75.0) && approx(p.y, 25.0));

        // triangle NE: on the apex->bottom-right edge
        let p = Anchor::NE.point_on_shape(ShapeKind::Triangle, &r);
        assert!(approx(p.x, 650.0 / 9.0) && approx(p.y, 400.0 / 9.0));

        // rect anchors unchanged: NE is the bbox corner
        let p = Anchor::NE.point_on_shape(ShapeKind::Rect, &r);
        assert!(approx(p.x, 100.0) && approx(p.y, 0.0));
    }

    #[test]
    fn collapsed_group_display_rect_is_chip() {
        let item = Item::Group {
            id: "g".into(),
            rect: Rect::new(100.0, 100.0, 400.0, 300.0),
            name: "g".into(),
            table: false,
            collapsed: true,
            members: vec![],
        };
        let r = item.display_rect();
        assert_eq!(r.w, GROUP_CHIP_W);
        assert_eq!(r.h, GROUP_CHIP_H);
        assert_eq!((r.x, r.y), (100.0, 100.0));
    }
}
