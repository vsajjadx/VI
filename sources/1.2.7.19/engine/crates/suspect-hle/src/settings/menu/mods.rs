//! VI optional-mod browser. It never loads or unloads foreign code while a title is running.
//! Choices use the launcher's existing per-ID next-session request files. The launcher still
//! verifies file hashes, game compatibility, dependencies, and conflicting selections on launch.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use suspect_gpu::overlay::suspect::theme;

use super::rows::Row;
use super::view::{Help, RowView};
use super::{Menu, CONFIRM, LEFT, RIGHT};

/// These labels also form the launcher browser's stable taxonomy.
const CATEGORIES: [&str; 12] = [
    "All categories", "Performance & fixes", "Graphics & camera", "Map & world",
    "Vehicles & travel", "Activities & jobs", "Character & wardrobe", "Immersion & life",
    "Missions & saves", "Tools, HUD & controls", "Audio & radio", "Other / new",
];

const FILTERS: [&str; 6] = ["All mods", "Enabled this run", "Next launch on", "Queued changes", "Files present", "Unavailable"];
const MAX_MODS: usize = 512; // bounded manifest, not the current catalog size

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Category,
    Filter,
    Search,
    Entry(usize),
    Empty,
}

#[derive(Clone, Debug)]
struct Entry {
    id: usize,
    name: String,
    category: usize,
    installed: bool,
    active: bool,
    saved_next: bool,
    offline: bool,
    chord: String,
    action: String,
    note: String,
    conflicts: Vec<usize>,
    requires: Vec<usize>,
    launch_fg_blocked: bool,
    framegen_blocked: bool,
    pending: Option<bool>,
}

impl Entry {
    fn next(&self) -> bool { self.pending.unwrap_or(self.saved_next) }
    fn changed(&self) -> bool { self.next() != self.active }
    fn launcher_only(&self) -> bool { self.id == 4 }
}

#[derive(Default)]
pub(super) struct Desk {
    entries: Vec<Entry>,
    pending: Option<PathBuf>,
    category: usize,
    filter: usize,
    query: String,
    typing: Option<Typing>,
}

struct Typing {
    text: String,
    held: Vec<u8>,
}

fn bit(s: &str) -> Option<bool> {
    match s { "0" => Some(false), "1" => Some(true), _ => None }
}

fn valid_word(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}

/// Treat the launch manifest as untrusted data; only numeric identifiers become file names.
/// Reject malformed manifests rather than silently changing a different mod's setting.
fn parse(text: &str) -> Option<Vec<Entry>> {
    if text.len() > 2 * 1024 * 1024 { return None; }
    let mut entries: Vec<Entry> = Vec::new();
    for line in text.lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        if !matches!(fields.len(), 10 | 11 | 12) { return None; }
        let [id, name, category, installed, active, offline, chord, action, conflicts, fg] = &fields[..10] else {
            return None;
        };
        let note = fields.get(10).copied().unwrap_or_default();
        if !note.is_empty() && !valid_word(note, 640) { return None; }
        let id: usize = id.parse().ok()?;
        if !(1..=MAX_MODS).contains(&id) || entries.iter().any(|entry| entry.id == id)
            || !valid_word(name, 160) || !valid_word(chord, 160) || !valid_word(action, 320) {
            return None;
        }
        let category = CATEGORIES.iter().position(|&s| s == *category).filter(|&i| i > 0).unwrap_or(CATEGORIES.len()-1);
        let ids = |list: &str| -> Option<Vec<usize>> {
            if list.is_empty() { Some(Vec::new()) } else {
                list.split(',').map(|v| v.parse().ok().filter(|n| (1..=MAX_MODS).contains(n) && *n != id)).collect::<Option<_>>()
            }
        };
        let conflicts = ids(conflicts)?;
        let requires = ids(fields.get(11).copied().unwrap_or_default())?;
        let active = bit(active)?;
        let framegen_blocked = bit(fg)?;
        entries.push(Entry { id, name: name.to_string(), category, installed: bit(installed)?, active, saved_next: active, offline: bit(offline)?,
            chord: chord.to_string(), action: action.to_string(), note: note.to_string(), conflicts, requires,
            launch_fg_blocked: framegen_blocked, framegen_blocked, pending: None });
    }
    if entries.is_empty() || entries.iter().any(|entry| entry.conflicts.iter().chain(&entry.requires).any(|id| !entries.iter().any(|other| other.id == *id))) {
        return None;
    }
    entries.sort_by(|a, b| a.category.cmp(&b.category).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())).then(a.id.cmp(&b.id)));
    Some(entries)
}

fn pending_path(path: PathBuf) -> Option<PathBuf> {
    // The launcher owns this absolute directory. Never interpret a mod-provided name as a path.
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_))) {
        return None; // never use UNC or device namespaces
    }
    let s = |p: &Path, name: &str| p.file_name().is_some_and(|v| v.to_string_lossy().eq_ignore_ascii_case(name));
    if path.is_absolute() && !path.components().any(|c| matches!(c, std::path::Component::ParentDir)) && s(&path, "pending") && path.parent().is_some_and(|p| s(p, "VI-Mods"))
        && path.parent().and_then(Path::parent).is_some_and(|p| s(p, "bin")) {
        Some(path)
    } else {
        None
    }
}

/// Keep the request writer local and reject symlink/reparse-point redirection anywhere on the path.
/// The launcher runs the same guard when it later consumes these files.
fn safe_local(path: &Path) -> bool {
    for part in path.ancestors() {
        match fs::symlink_metadata(part) {
            Ok(meta) => {
                if meta.file_type().is_symlink() { return false; }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x400 != 0 { return false; } // FILE_ATTRIBUTE_REPARSE_POINT
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {},
            Err(_) => return false,
        }
    }
    true
}

fn file(dir: &Path, id: usize) -> PathBuf {
    dir.join(format!("{id:02}.txt"))
}

/// Saved choices may change when VI Settings is open alongside the game. The separate launcher
/// sidecar is a tiny, atomic, versioned snapshot. Its bits are indexed by mod ID, not display order.
fn read_selection(dir: &Path, count: usize) -> Option<(bool, Vec<bool>)> {
    let path = dir.parent()?.join("selection-v1.txt");
    if !safe_local(&path) || fs::metadata(&path).ok()?.len() > (MAX_MODS + 64) as u64 { return None; }
    let text = fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    if lines.next()? != "VI-MOD-SELECTION-1" { return None; }
    let fg = bit(lines.next()?)?;
    let bits = lines.next()?;
    if bits.len() != count || lines.next().is_some() || !bits.bytes().all(|b| matches!(b, b'0' | b'1')) { return None; }
    Some((fg, bits.bytes().map(|b| b == b'1').collect()))
}

fn read_pending(dir: &Path, id: usize) -> Option<bool> {
    // These files contain at most one digit. Don't load an arbitrary unexpectedly large file.
    let path = file(dir, id);
    if !safe_local(&path) || fs::metadata(&path).ok()?.len() > 16 { return None; }
    bit(fs::read_to_string(path).ok()?.trim())
}

/// Atomic replacement ensures the launcher never sees a partly written request.
fn save_pending(dir: &Path, id: usize, desired: bool) -> io::Result<()> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let path = file(dir, id);
    if !safe_local(&path) { return Err(io::Error::new(io::ErrorKind::PermissionDenied, "Redirected mod settings path.")); }
    fs::create_dir_all(dir)?;
    if !safe_local(&path) { return Err(io::Error::new(io::ErrorKind::PermissionDenied, "Redirected mod settings path.")); }
    let temp = dir.join(format!(".{id:02}.{}.{}.tmp", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed)));
    let result = (|| {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&temp)?;
        f.write_all(if desired { b"1" } else { b"0" })?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, &path)
    })();
    if result.is_err() { let _ = fs::remove_file(temp); }
    result
}

impl Desk {
    pub(super) fn at_start() -> Self {
        let entries = (|| {
            let mut text = std::env::var("VI_MOD_MENU_V1").ok()?;
            let count = std::env::var("VI_MOD_MENU_CHUNKS").ok().and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
            if !(1..=128).contains(&count) { return None; }
            for i in 1..count {
                text.push('\n');
                text.push_str(&std::env::var(format!("VI_MOD_MENU_V1_{i}")).ok()?);
            }
            parse(&text)
        })().unwrap_or_default();
        let pending = std::env::var_os("VI_MOD_PENDING").map(PathBuf::from).and_then(pending_path);
        let mut desk = Self { entries, pending, ..Default::default() };
        desk.refresh();
        desk
    }

    pub(super) fn stop_typing(&mut self) { self.typing = None; }

    pub(super) fn refresh(&mut self) {
        let Some(dir) = &self.pending else { return };
        let count = self.entries.iter().map(|entry| entry.id).max().unwrap_or_default();
        let saved = read_selection(dir, count);
        for entry in &mut self.entries {
            entry.saved_next = saved.as_ref().map_or(entry.active, |(_, bits)| bits[entry.id - 1]);
            // This route requires FG off in the launcher. Track next-run settings, not the live F2 state.
            entry.framegen_blocked = saved.as_ref().map_or(entry.launch_fg_blocked, |(fg, _)| entry.id == 76 && *fg);
            entry.pending = if entry.launcher_only() { None } else { read_pending(dir, entry.id) };
        }
    }

    fn entry(&self, id: usize) -> Option<&Entry> { self.entries.iter().find(|entry| entry.id == id) }

    fn pending_count(&self) -> usize { self.entries.iter().filter(|entry| entry.changed()).count() }

    fn matching(&self, entry: &Entry) -> bool {
        (self.category == 0 || self.category == entry.category)
            && match self.filter { 1 => entry.active, 2 => entry.next(), 3 => entry.changed(), 4 => entry.installed,
                5 => !entry.installed, _ => true }
            && self.query.split_whitespace().all(|word| {
                entry.name.to_lowercase().contains(word)
                    || entry.id.to_string().contains(word)
                    || format!("{:02}", entry.id).contains(word)
                    || CATEGORIES[entry.category].to_lowercase().contains(word)
            })
    }

    fn first_in_group(&self, id: usize) -> Option<&'static str> {
        let entry = self.entry(id)?;
        self.entries.iter().filter(|e| e.category == entry.category && self.matching(e)).next().filter(|e| e.id == id)?;
        Some(CATEGORIES[entry.category])
    }

    fn blocked(&self, entry: &Entry) -> Option<String> {
        if entry.launcher_only() {
            return Some("Change the trainer in VI Settings. F3 opens it when enabled.".into());
        }
        if self.pending.is_none() { return Some("Mod settings are unavailable in this run. Start through VI launcher.".into()); }
        // Disabling is safe except when another next-session mod still requires this one.
        if entry.next() {
            let dependents: Vec<_> = self.entries.iter().filter(|other| other.next() && other.requires.contains(&entry.id))
                .map(|other| other.name.as_str()).collect();
            if !dependents.is_empty() { return Some(format!("Required by {}. Switch those off first.", dependents.join(", "))); }
            return None;
        }
        if !entry.installed {
            return Some(if entry.offline { "Import its verified offline pack in VI Settings." } else { "Download or repair it in VI Settings > Mods." }.into());
        }
        if entry.framegen_blocked { return Some("Turn Frame Generation off in the launcher before enabling this mod.".into()); }
        let missing: Vec<_> = self.entries.iter().filter(|other| entry.requires.contains(&other.id) && !other.next())
            .map(|other| other.name.as_str()).collect();
        if !missing.is_empty() { return Some(format!("Requires {} next launch. Enable the required mod first.", missing.join(", "))); }
        let conflicts: Vec<_> = self.entries.iter().filter(|other| other.id != entry.id && other.next() &&
            (entry.conflicts.contains(&other.id) || other.conflicts.contains(&entry.id))).map(|other| other.name.as_str()).collect();
        if !conflicts.is_empty() {
            return Some(format!("Conflicts next launch with {}. Switch those off first.", conflicts.join(", ")));
        }
        None
    }

    fn toggle(&mut self, id: usize) -> Result<String, String> {
        self.refresh();
        let entry = self.entry(id).ok_or("This mod is not in the launch manifest.")?;
        if let Some(reason) = self.blocked(entry) { return Err(reason); }
        let dir = self.pending.as_ref().ok_or("Pending folder unavailable.")?;
        let desired = !entry.next();
        let active = entry.active;
        let name = entry.name.clone();
        // Write even when clearing a change, because an earlier controller request may still exist.
        save_pending(dir, id, desired).map_err(|e| format!("Could not queue this change: {e}"))?;
        self.refresh();
        if self.entry(id).is_none_or(|entry| entry.next() != desired) { return Err("Could not read back the queued choice.".into()); }
        Ok(if desired == active { format!("{name}: queued change cancelled.") }
            else { format!("{name}: {} next launch.", if desired { "ON" } else { "OFF" }) })
    }
}

pub(super) fn lines(menu: &Menu) -> Vec<Row> {
    let mut rows = vec![Row::Mod(Line::Category), Row::Mod(Line::Filter), Row::Mod(Line::Search)];
    rows.extend(menu.mods.entries.iter().filter(|entry| menu.mods.matching(entry)).map(|entry| Row::Mod(Line::Entry(entry.id))));
    if rows.len() == 3 { rows.push(Row::Mod(Line::Empty)); }
    rows
}

pub(super) fn group(menu: &Menu, line: Line) -> Option<&'static str> {
    match line {
        Line::Category => Some("Browse"),
        Line::Entry(id) => menu.mods.first_in_group(id),
        _ => None,
    }
}

pub(super) fn pending_count(menu: &Menu) -> usize { menu.mods.pending_count() }
pub(super) fn is_typing(menu: &Menu) -> bool { menu.mods.typing.is_some() }

/// A controller shortcut brings the browse rows back immediately in long lists.
pub(super) fn jump(menu: &mut Menu, clear: bool) {
    if clear {
        menu.mods.query.clear();
        menu.mods.filter = 0;
        menu.mods.category = 0;
    }
    menu.set_cursor(0);
    menu.top[menu.page as usize] = 0;
    menu.bar = None;
}

pub(super) fn typed(menu: &mut Menu, keys: &[u8], cancel: bool) -> bool {
    if cancel { menu.mods.stop_typing(); return true; }
    let Some(typing) = &mut menu.mods.typing else { return false };
    let mut changed = false;
    let fresh = keys.iter().copied().filter(|key| !typing.held.contains(key)).collect::<Vec<_>>();
    typing.held = keys.to_vec();
    for key in fresh {
        match key {
            0x0D => {
                let query = typing.text.trim().to_lowercase();
                menu.mods.query = query;
                menu.mods.typing = None;
                menu.set_cursor(2);
                menu.top[menu.page as usize] = 0;
                return true;
            }
            0x1B => { menu.mods.stop_typing(); return true; }
            0x08 => { changed |= typing.text.pop().is_some(); }
            _ => {
                let c = match key {
                    b'A'..=b'Z' => char::from(key).to_ascii_lowercase(),
                    b'0'..=b'9' => char::from(key),
                    0x60..=0x69 => char::from(key - 0x60 + b'0'),
                    0x20 if !typing.text.is_empty() && !typing.text.ends_with(' ') => ' ',
                    _ => continue,
                };
                if typing.text.len() < 48 { typing.text.push(c); changed = true; }
            }
        }
    }
    changed
}

pub(super) fn act(menu: &mut Menu, line: Line, held: u32) {
    let direction = if held & LEFT != 0 { -1 } else { 1 };
    let choose = held & (LEFT | RIGHT | CONFIRM) != 0;
    if !choose { return; }
    let step = |at: usize, count: usize| (at as isize + direction).rem_euclid(count as isize) as usize;
    match line {
        Line::Category => {
            menu.mods.category = step(menu.mods.category, CATEGORIES.len());
            menu.top[menu.page as usize] = 0;
        }
        Line::Filter => {
            menu.mods.filter = step(menu.mods.filter, FILTERS.len());
            menu.top[menu.page as usize] = 0;
        }
        Line::Search if held & LEFT != 0 => { menu.mods.query.clear(); menu.top[menu.page as usize] = 0; }
        Line::Search if held & (CONFIRM | RIGHT) != 0 => {
            menu.mods.typing = Some(Typing { text: menu.mods.query.clone(), held: vec![0x0D] });
        }
        Line::Entry(id) if held & CONFIRM != 0 => {
            // Explicit Enter/A/click only. A browsing arrow held down must not toggle a mod repeatedly.
            menu.note = Some(match menu.mods.toggle(id) { Ok(note) => note, Err(note) => note });
            let at = lines(menu).iter().position(|&row| row == Row::Mod(line)).unwrap_or_else(|| menu.cursor().min(lines(menu).len()-1));
            menu.set_cursor(at);
        }
        _ => {}
    }
}

pub(super) fn row_view(menu: &Menu, line: Line) -> RowView {
    let desk = &menu.mods;
    match line {
        Line::Category => RowView { label: "Category".into(), value: CATEGORIES[desk.category].into(), arrows: true, ..Default::default() },
        Line::Filter => RowView { label: "Show".into(), value: FILTERS[desk.filter].into(), arrows: true, ..Default::default() },
        Line::Search => RowView { label: "Search by name or ID".into(), value: desk.typing.as_ref().map_or_else(|| {
            if desk.query.is_empty() { "Any".into() } else { desk.query.clone() }
        }, |typing| format!("{}_", typing.text)), arrows: true, editing: desk.typing.is_some(), ..Default::default() },
        Line::Empty => RowView { label: if desk.entries.is_empty() { "Catalog not available" } else { "No matching mods" }.into(),
            value: "Change filters".into(), quiet: true, ..Default::default() },
        Line::Entry(id) => {
            let Some(entry) = desk.entry(id) else { return RowView::default() };
            let blocked = desk.blocked(entry).is_some();
            let (state, tag) = if entry.changed() {
                (if entry.next() { "ON next launch" } else { "OFF next launch" }, Some(("Queued", theme::WARN)))
            } else if entry.active {
                ("Enabled this run", Some(("Active", theme::ACCENT)))
            } else if !entry.installed {
                (if entry.offline { "Offline pack" } else { "Download" }, Some(("Missing", theme::WARN)))
            } else if entry.launcher_only() {
                ("Launcher only", None)
            } else if desk.pending.is_none() {
                ("Read only", None)
            } else if entry.framegen_blocked {
                ("Needs FG off", Some(("Blocked", theme::WARN)))
            } else if blocked {
                ("Blocked", Some(("Check details", theme::WARN)))
            } else {
                ("Off", None)
            };
            RowView { label: format!("{:02}  {}", entry.id, entry.name), value: state.into(), tag,
                quiet: blocked && !entry.active && !entry.changed(), ..Default::default() }
        }
    }
}

pub(super) fn help(menu: &Menu, line: Line) -> Help {
    let desk = &menu.mods;
    match line {
        Line::Category => Help { name: "Browse by category".into(), about: "Use Left/Right or the category row to find a group. Names and groups match VI Settings.".into(),
            ..Default::default() },
        Line::Filter => Help { name: "Filter mod status".into(), about: "Find enabled mods, next-launch choices, queued changes, installed files or missing routes.".into(),
            facts: vec![("Catalog".into(), format!("{} mods", desk.entries.len()), theme::WHITE), ("Queued".into(), desk.pending_count().to_string(), theme::WARN)], ..Default::default() },
        Line::Search => Help { name: "Search the catalog".into(), about: "Enter or click to type letters, numbers or spaces; Enter applies. Left clears. Controller users can browse all categories and filters.".into(),
            ..Default::default() },
        Line::Empty => Help { name: "No results".into(), about: "Clear search or choose another category. If the catalog is unavailable, open the game from the current VI launcher.".into(), ..Default::default() },
        Line::Entry(id) => {
            let Some(entry) = desk.entry(id) else { return Help::default() };
            let blocked = desk.blocked(entry);
            let mut facts = vec![
                ("This session".into(), if entry.active { "Enabled" } else { "Off" }.into(), if entry.active { theme::ACCENT } else { theme::DIM }),
                ("Next launch".into(), if entry.next() { "On" } else { "Off" }.into(), if entry.changed() { theme::WARN } else { theme::WHITE }),
                ("Files".into(), if entry.installed { "Present" } else if entry.offline { "Offline pack needed" } else { "Download needed" }.into(), theme::TEXT),
            ];
            if !entry.requires.is_empty() {
                let needs = desk.entries.iter().filter(|other| entry.requires.contains(&other.id))
                    .map(|other| other.name.as_str()).collect::<Vec<_>>().join(", ");
                facts.push(("Requires".into(), needs, theme::TEXT));
            }
            if entry.chord != "off" { facts.push(("Controller".into(), entry.chord.clone(), theme::TEXT)); }
            if entry.action != "Next launch" && entry.action != "Off" {
                facts.push(("In-game action".into(), entry.action.clone(), theme::TEXT));
            }
            Help { name: format!("{:02}  {}", entry.id, entry.name),
                about: if entry.launcher_only() { "Managed in the launcher. Its shortcut opens the running trainer only.".into() }
                    else { "Enter / A / click queues the opposite choice for the next launch. No plugin is hot-loaded or unloaded. This session reflects the launch selection; use the mod action after closing F1.".into() },
                card: true, facts,
                effect: (!entry.launcher_only()).then(|| ("Requires next launch".into(), theme::WARN)),
                reason: blocked.map(|reason| (reason, theme::WARN)),
                status: (!entry.note.is_empty()).then(|| (entry.note.clone(), theme::TEXT)),
                ..Default::default() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manifest() -> &'static str {
        "120\tNo Star Glare\tGraphics & camera\t1\t0\t0\toff\tNext launch\t113\t0\n\
         113\tGlass Car Screen\tVehicles & travel\t1\t1\t0\tr1+right\tF7\t120\t0\tDashboard in supported vehicles. Use F7 when seated.\n\
         121\tTest future route\tMap & world\t0\t0\t1\toff\tNext launch\t\t0\n\
         76\tStorm Chaser\tActivities & jobs\t1\t0\t0\toff\tNext launch\t\t1\n\
         04\tVI Trainer\tTools, HUD & controls\t1\t1\t0\tcreate+circle\tF3\t\t0"
    }
    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vi-mod-menu-test-{}-{:?}", std::process::id(), std::thread::current().id())).join("bin/VI-Mods/pending");
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    #[test]
    fn groups_filters_search_and_future_ids() {
        let mut desk = Desk { entries: parse(manifest()).unwrap(), ..Default::default() };
        assert_eq!(desk.entries.len(), 5);
        assert_eq!(desk.entries[0].id, 120); // fixed shared category order
        desk.category = 3;
        assert_eq!(desk.entries.iter().filter(|e| desk.matching(e)).map(|e| e.id).collect::<Vec<_>>(), [121]);
        desk.category = 0;
        desk.filter = 1;
        assert_eq!(desk.entries.iter().filter(|e| desk.matching(e)).count(), 2);
        desk.filter = 0;
        desk.query = "glass 113".into();
        assert_eq!(desk.entries.iter().filter(|e| desk.matching(e)).count(), 1);
        assert_eq!(desk.first_in_group(113), Some("Vehicles & travel"));
    }
    #[test]
    fn queued_changes_conflict_guard_and_atomic_readback() {
        let dir = temp();
        let mut desk = Desk { entries: parse(manifest()).unwrap(), pending: Some(dir.clone()), ..Default::default() };
        assert!(desk.toggle(120).unwrap_err().contains("Glass Car Screen"));
        assert!(desk.toggle(121).unwrap_err().contains("offline pack"));
        assert!(desk.toggle(76).unwrap_err().contains("Frame Generation"));
        assert!(desk.toggle(4).unwrap_err().contains("trainer"));
        assert!(desk.toggle(113).unwrap().contains("OFF next launch"));
        assert_eq!(read_pending(&dir, 113), Some(false));
        assert!(desk.toggle(120).unwrap().contains("ON next launch"));
        assert_eq!(desk.pending_count(), 2);
        assert!(desk.toggle(113).unwrap_err().contains("No Star Glare"));
        assert!(desk.toggle(120).unwrap().contains("cancelled"));
        assert_eq!(read_pending(&dir, 120), Some(false));
        assert_eq!(desk.pending_count(), 1);
        assert!(desk.toggle(113).unwrap().contains("cancelled"));
        assert_eq!(desk.pending_count(), 0);
        for id in [113,120] { fs::remove_file(file(&dir, id)).unwrap(); }
    }
    #[test]
    fn separate_launcher_saved_choices_and_pending_overrides_stay_synchronized() {
        let dir = temp();
        let sidecar = dir.parent().unwrap().join("selection-v1.txt");
        let mut bits = vec!['0'; 121];
        bits[119] = '1'; // next launch wants 120, while the current title still has 113
        let content = |fg: bool, bits: &[char]| format!("VI-MOD-SELECTION-1\n{}\n{}\n", u8::from(fg), bits.iter().collect::<String>());
        fs::write(&sidecar, content(true, &bits)).unwrap();
        let mut desk = Desk { entries: parse(manifest()).unwrap(), pending: Some(dir.clone()), ..Default::default() };
        desk.refresh();
        assert!(desk.entry(113).unwrap().active && !desk.entry(113).unwrap().next());
        assert!(!desk.entry(120).unwrap().active && desk.entry(120).unwrap().next());
        assert!(desk.entry(76).unwrap().framegen_blocked);
        assert!(desk.toggle(120).unwrap().contains("cancelled"));
        assert!(!desk.entry(120).unwrap().next());
        bits[112] = '1'; // separate launcher Save updates choices again; pending 120 stays authoritative
        fs::write(&sidecar, content(false, &bits)).unwrap();
        desk.refresh();
        assert!(desk.entry(113).unwrap().next());
        assert!(!desk.entry(120).unwrap().next());
        assert!(!desk.entry(76).unwrap().framegen_blocked);
        fs::write(&sidecar, "invalid\n").unwrap();
        desk.refresh();
        assert!(desk.entry(113).unwrap().next() && desk.entry(76).unwrap().framegen_blocked);
        fs::remove_file(sidecar).unwrap();
        fs::remove_file(file(&dir,120)).unwrap();
    }
    #[test]
    fn required_mods_must_be_enabled_before_dependents_and_cannot_be_disabled_first() {
        let dir = temp();
        let text = format!("{}\n122\tInterior extension\tMap & world\t1\t0\t0\toff\tNext launch\t\t0\tExtension note\t113", manifest());
        let mut desk = Desk { entries: parse(&text).unwrap(), pending: Some(dir.clone()), ..Default::default() };
        assert!(desk.toggle(122).unwrap().contains("ON next launch"));
        assert!(desk.toggle(113).unwrap_err().contains("Interior extension"));
        assert!(desk.toggle(122).unwrap().contains("cancelled"));
        assert!(desk.toggle(113).unwrap().contains("OFF next launch"));
        assert!(desk.toggle(122).unwrap_err().contains("Glass Car Screen"));
        assert!(desk.toggle(113).unwrap().contains("cancelled"));
        assert!(desk.toggle(122).unwrap().contains("ON next launch"));
        for id in [113,122] { fs::remove_file(file(&dir, id)).unwrap(); }
    }
    #[test]
    fn real_menu_keyboard_pad_navigation_and_status() {
        use super::super::{pages, rows::Page, tests, Poll, CONFIRM, LEFT, RIGHT, DOWN};
        let Some(mut r) = tests::alone_in("settings::menu::mods::tests::real_menu_keyboard_pad_navigation_and_status",
            "upscaler = dlss\nframe_generation = off\n", &[("VI_F1_FG_LIMITS", "0,0,0,0,2,2,6")]) else { return };
        let dir = r.dir.join("bin/VI-Mods/pending");
        r.menu.mods = Desk { entries: parse(manifest()).unwrap(), pending: Some(dir.clone()), ..Default::default() };
        assert!(r.menu.held.pages().any(|def| def.page == Page::Mods));
        pages::go_to(&mut r.menu, Row::Mod(Line::Category));
        r.tap(RIGHT);
        assert_eq!(r.menu.mods.category, 1);
        r.tap(LEFT);
        assert_eq!(r.menu.mods.category, 0);
        r.tap(DOWN);
        assert_eq!(r.menu.selected(), Some(Row::Mod(Line::Filter)));
        r.tap(RIGHT);
        assert_eq!(r.menu.mods.filter, 1);
        assert!(r.menu.rows().contains(&Row::Mod(Line::Entry(113))) && !r.menu.rows().contains(&Row::Mod(Line::Entry(120))));
        r.tap(LEFT);
        r.tap(DOWN);
        assert_eq!(r.menu.selected(), Some(Row::Mod(Line::Search)));
        r.tap(CONFIRM);
        assert!(is_typing(&r.menu));
        for &key in b"GLASS" {
            r.menu.poll(&Poll { keys: &[key], anything: true, ..Default::default() });
            r.menu.poll(&Poll::default());
        }
        r.menu.poll(&Poll { keys: &[0x0D], held: CONFIRM, anything: true, ..Default::default() });
        r.menu.poll(&Poll::default());
        assert!(!is_typing(&r.menu));
        assert_eq!(r.menu.rows(), [Row::Mod(Line::Category), Row::Mod(Line::Filter), Row::Mod(Line::Search), Row::Mod(Line::Entry(113))]);
        r.tap(DOWN);
        assert_eq!(r.menu.selected(), Some(Row::Mod(Line::Entry(113))));
        r.tap(CONFIRM);
        assert_eq!(read_pending(&dir, 113), Some(false));
        let picture = pages::text_of(&mut r.menu);
        assert!(picture.contains("Glass Car Screen") && picture.contains("OFF next launch") && picture.contains("Queued mod changes: 1") && picture.contains("Dashboard in supported vehicles"), "{picture}");
        if let Some(path) = std::env::var_os("SUSPECT_TEST_MODS_PICTURE") {
            let png = suspect_gpu::overlay::suspect::scene::snapshot(&pages::scene(&mut r.menu),1.0);
            fs::write(path,png).unwrap();
        }
        r.tap(CONFIRM);
        assert_eq!(read_pending(&dir, 113), Some(true));
        assert_eq!(r.menu.mods.pending_count(), 0);
        r.tap(super::super::DISCARD);
        assert!(r.menu.mods.query.is_empty());
        assert_eq!(r.menu.selected(), Some(Row::Mod(Line::Category)));
        pages::go_to(&mut r.menu, Row::Mod(Line::Entry(113)));
        r.tap(super::super::APPLY);
        assert_eq!(r.menu.selected(), Some(Row::Mod(Line::Category)));
    }
    #[test]
    fn malformed_manifest_and_unknown_conflicts_are_rejected() {
        assert!(parse("x\tTest\tMap & world\t1\t0\t0\toff\tNext launch\t\t0").is_none());
        assert!(parse("1\tTest\tMap & world\t1\t0\t0\toff\tNext launch\t2\t0").is_none());
        assert!(parse(&format!("{0}\n{0}", manifest())).is_none());
        assert!(pending_path(PathBuf::from("bin/VI-Mods/pending")).is_none());
        assert!(pending_path(temp()).is_some());
    }
}
