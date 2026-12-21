use bolod_core::Board;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize)]
pub struct BoardMeta {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub modified: std::time::SystemTime,
}

pub fn boards_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("bolod")
        .join("boards")
}

pub fn ensure_dir() -> PathBuf {
    let d = boards_dir();
    std::fs::create_dir_all(&d).ok();
    d
}

pub fn board_path(id: &str) -> PathBuf {
    ensure_dir().join(format!("{}.json", id))
}

pub fn save(board: &Board) -> std::io::Result<PathBuf> {
    let p = board_path(&board.id);
    let s = serde_json::to_string_pretty(board).map_err(std::io::Error::other)?;
    // write-then-rename so a crash mid-save can't leave a truncated board
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, s)?;
    std::fs::rename(&tmp, &p)?;
    Ok(p)
}

pub fn load(path: &PathBuf) -> std::io::Result<Board> {
    let s = std::fs::read_to_string(path)?;
    let mut board: Board = serde_json::from_str(&s).map_err(std::io::Error::other)?;
    // Recognize grids from the original picker by their name and cell style.
    let shapes: std::collections::HashSet<_> = board.items.iter().filter_map(|item| match item {
        bolod_core::Item::Shape { id, kind: bolod_core::ShapeKind::Rect, stroke, .. }
            if stroke == "#94A3B8" => Some(id.clone()),
        _ => None,
    }).collect();
    for item in &mut board.items {
        if let bolod_core::Item::Group { name, members, table, .. } = item {
            if name == "Table" && !members.is_empty() && members.iter().all(|id| shapes.contains(id)) {
                *table = true;
            }
        }
    }
    Ok(board)
}

pub fn list() -> Vec<BoardMeta> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(boards_dir()) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let id = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let name = std::fs::read_to_string(&p)
                .ok()
                .and_then(|s| serde_json::from_str::<Board>(&s).ok())
                .map(|b| b.name)
                .unwrap_or_else(|| id.clone());
            let modified = std::fs::metadata(&p)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            out.push(BoardMeta {
                id,
                name,
                path: p,
                modified,
            });
        }
    }
    out.sort_by_key(|b| std::cmp::Reverse(b.modified));
    out
}

/// Where PNG exports are written: `%LOCALAPPDATA%\bolod\exports\`.
pub fn exports_dir() -> PathBuf {
    let d = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("bolod")
        .join("exports");
    std::fs::create_dir_all(&d).ok();
    d
}

pub fn delete_board(path: &PathBuf) -> std::io::Result<()> {
    std::fs::remove_file(path)
}

/// User preferences persisted to `%LOCALAPPDATA%\bolod\settings.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    /// "light" | "dark" | absent = follow the OS.
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default = "default_autosave")]
    pub autosave: bool,
    /// Display name used as the author on comments. Empty = not set yet.
    #[serde(default)]
    pub user_name: String,
}

fn default_autosave() -> bool {
    true
}

pub fn settings_file() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("bolod")
        .join("settings.json")
}

pub fn load_settings() -> Settings {
    std::fs::read_to_string(settings_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(s: &Settings) -> std::io::Result<()> {
    let p = settings_file();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).ok();
    }
    let s = serde_json::to_string_pretty(s).map_err(std::io::Error::other)?;
    std::fs::write(&p, s)
}
