//! The values as the engine holds them, read through [`OverlaySettings`] and `settings::own`, and the one place
//! that changes them. Everything here may be called with the menu's lock held: neither of the two calls the menu.

use suspect_ingame_ui::host::{LockReason, SAVED_PRESET_SLOTS};
use suspect_ingame_ui::restart::RestartTracker;
use suspect_ingame_ui::settings::{SETTING_COUNT, value};
use suspect_ingame_ui::{
    AchievementFilter, AchievementRowView, AchievementSettingsView, AchievementToastPosition, AchievementToastsMode, AchievementsSnapshot,
    IdSet, OverlayHost, PipelineBase, SettingId, Settings, When,
};
use suspect_settings_core::offered;
use suspect_settings_core::own::OWN;
use suspect_settings_core::presets;
use suspect_settings_core::registry::When as OwnWhen;
use suspect_settings_core::toml::UnifiedDoc;

use super::rows::{Notice, Row, at_once, is_a_set};
use super::{saved, words};
use crate::modules::gameinput::mouse::{Profile, rebind, set_profile};
use crate::settings::overlay::{timing_for, unchosen};
use crate::settings::{OverlaySettings, own, unified_config};

/// Why a change was not made, or not kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Refused,
    /// In force, but the file could not be written.
    NotSaved,
}

/// What fixes a row for this start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lock {
    Reason(LockReason),
    Variable(&'static str),
}

pub(super) struct Held {
    engine: Settings,
    /// What this run has of the options that wait for the next start.
    running: RestartTracker,
    /// Applied, but taken only at the next start although the option is of those taken at once.
    waiting: IdSet,
    // Recompute when opening or applying. A renderer reset is live, a
    // process restart is a launcher setting. Do not scan on each paint.
    launch_only: IdSet,
    visible_pages: [bool; super::rows::PAGES.len()],
    /// The settings file as of the last [`Held::read`], with what is about to be written.
    file: UnifiedDoc,
    /// The options a set (a preset, a picture mode) wrote into the file for the next start: the engine still holds the
    /// values from before it.
    rewritten: IdSet,
    locks: [Option<LockReason>; SETTING_COUNT],
    locked: IdSet,
    pub(super) clamped: IdSet,
    /// A value the engine's table has no choice for, as it reads.
    custom: Vec<Option<String>>,
    presets: [Option<String>; SAVED_PRESET_SLOTS],
    base: Option<PipelineBase>,
    own: Vec<&'static str>,
    own_running: Vec<&'static str>,
    pub(super) achievements: Box<AchievementsSnapshot>,
    pub(super) filter: AchievementFilter,
    /// The output's size, (0, 0) while it is not known.
    pub(super) output: (u32, u32),
}

/// The latency's choice that is frame warp.
pub(super) const WARP: u16 = 3;
const VOLUME_STEPS: u16 = 11;
const FILTERS: [AchievementFilter; 3] = AchievementFilter::ALL;
const TOASTS: [AchievementToastsMode; 3] = [AchievementToastsMode::Auto, AchievementToastsMode::On, AchievementToastsMode::Off];
const POSITIONS: [AchievementToastPosition; 4] = [
    AchievementToastPosition::TopCenter,
    AchievementToastPosition::BottomCenter,
    AchievementToastPosition::TopRight,
    AchievementToastPosition::BottomRight,
];

pub(super) fn file_now() -> UnifiedDoc {
    unified_config::active_path().and_then(|path| unified_config::canonical_snapshot(&path).ok()).unwrap_or_default()
}

fn own_now() -> Vec<&'static str> {
    OWN.iter().map(|def| own::get(def.key)).collect()
}

impl Held {
    /// The values at the start, from which the next start's differ.
    pub(super) fn at_start() -> Held {
        let engine = OverlaySettings.snapshot().unwrap_or_default();
        let mut held = Held {
            engine,
            running: RestartTracker::new(engine),
            waiting: IdSet::default(),
            launch_only: IdSet::default(),
            visible_pages: [true; super::rows::PAGES.len()],
            file: UnifiedDoc::new(),
            rewritten: IdSet::default(),
            locks: [None; SETTING_COUNT],
            locked: IdSet::default(),
            clamped: IdSet::default(),
            custom: Vec::new(),
            presets: [const { None }; SAVED_PRESET_SLOTS],
            base: None,
            own: own_now(),
            own_running: own_now(),
            achievements: Box::default(),
            filter: AchievementFilter::All,
            output: (0, 0),
        };
        held.read();
        held
    }

    /// Reads everything again: when the menu opens and after a change.
    pub(super) fn read(&mut self) {
        let host = OverlaySettings;
        if let Some(engine) = host.snapshot() {
            self.engine = engine;
        }
        self.locks = SettingId::ALL.map(|id| host.lock_reason(id));
        self.locked = SettingId::ALL.into_iter().filter(|id| self.locks[id.index()].is_some()).collect();
        self.clamped = SettingId::ALL.into_iter().filter(|&id| host.clamped(id)).collect();
        self.custom = SettingId::ALL.map(|id| host.custom_label(id).map(|line| line.as_str().to_owned())).into();
        self.presets = host.saved_preset_names().map(|name| name.map(|line| line.as_str().to_owned()));
        self.base = host.pipeline_base();
        self.own = own_now();
        self.output = crate::settings::effective_resolution().unwrap_or_default();
        self.file = file_now();
        self.take_rewritten();
        self.read_achievements();
        self.adopt(&SettingId::ALL);
        if crate::settings::vi_limits().is_some() {
            self.launch_only = SettingId::ALL.into_iter().filter(|&id| {
                let row = Row::Engine(id);
                if super::rows::left_out(id) { return false; }
                self.pending(row) || host.timing(id) == When::Start ||
                    self.choices(row).into_iter().any(|v| self.timing(row, v) == When::Start)
            }).collect();
            // Rebuild the sidebar only when the settings change, never per frame.
            for def in &super::rows::PAGES {
                let rows = super::rows::on_page(def.page, self.raw_fields(), 0);
                self.visible_pages[def.page as usize] = rows.into_iter().any(|row| !self.launcher_only(row));
            }
        }
        self.visible_pages[super::rows::Page::Mods as usize] = crate::settings::vi_limits().is_some() || std::env::var_os("VI_MOD_MENU_V1").is_some();
    }

    pub(super) fn pages(&self) -> impl Iterator<Item = &'static super::rows::PageDef> + '_ {
        super::rows::PAGES.iter().filter(|def| self.visible_pages[def.page as usize])
    }

    /// Reads again what changes by itself while the menu is open: the shown rows and Suspect's options (a key changed
    /// one, or a script) and the achievements.
    pub(super) fn glance(&mut self, rows: &[Row]) {
        let ids: Vec<SettingId> = rows.iter().filter_map(|row| if let Row::Engine(id) = row { Some(*id) } else { None }).collect();
        for &id in &ids {
            self.engine = match OverlaySettings.current(id) {
                Some(v) => self.engine.with(id, v),
                None => self.engine.with_unknown(id),
            };
        }
        self.own = own_now();
        self.take_rewritten();
        self.adopt(&ids);
        self.read_achievements();
    }

    fn read_achievements(&mut self) {
        if let Some(now) = OverlaySettings.achievements_snapshot() {
            *self.achievements = now;
        }
    }

    /// A set of options was written into the file: finds which.
    fn note_rewritten(&mut self) {
        let before = std::mem::replace(&mut self.file, file_now());
        for id in SettingId::ALL.into_iter().filter(|id| self.locks[id.index()].is_none()) {
            let row = Row::Engine(id);
            // Neither a set itself, nor what the player changes at once.
            let Some(usual) = self.default_of(row).filter(|_| !at_once(row)) else { continue };
            if saved::value_or(&before, row, Some(usual)) != self.saved(row) {
                self.rewritten.insert(id);
            }
        }
    }

    /// A preset was written over `before`: a ray tracing preset or an FPS mode whose fields it set does nothing any more
    /// and goes back to its default, as the launcher has it.
    fn leave_governed(&mut self, before: &UnifiedDoc) {
        for key in presets::GOVERNING {
            let set = |&(section, field): &(&str, &str)| {
                let now = self.file.get(section, field);
                now.is_some() && now != before.get(section, field)
            };
            if presets::governed(key, own::get(key)).iter().any(set)
                && let Some(def) = OWN.iter().find(|def| def.key == key)
            {
                own::set(key, def.default);
            }
        }
    }

    /// The options a set wrote are as the file has them, and wait for the next start whatever they are.
    fn take_rewritten(&mut self) {
        for id in self.rewritten.iter() {
            if let Some(v) = self.saved(Row::Engine(id)) {
                self.engine.set(id, v);
                self.waiting.insert(id);
            }
        }
    }

    /// What is taken at once runs as it is held.
    fn adopt(&mut self, ids: &[SettingId]) {
        for &id in ids {
            if self.engine.known(id) != self.running.applied().known(id) && !self.waiting.contains(id) && OverlaySettings.timing(id) != When::Start {
                self.running.adopt(id, &self.engine);
            }
        }
    }

    // ---- Reading ------------------------------------------------------------------

    /// The settings file, as of the last [`Held::read`].
    pub(super) fn file(&self) -> &UnifiedDoc {
        &self.file
    }

    /// The value the file has for `row`, its default where it has none. Not always the one [`Held::value`] has: what
    /// nobody chose is shown there as the engine or the title has it.
    pub(super) fn saved(&self, row: Row) -> Option<u16> {
        saved::value_or(&self.file, row, self.default_of(row))
    }

    /// Whether choosing `v` for `row` would change nothing.
    pub(super) fn has(&self, row: Row, v: u16) -> bool {
        self.value(row) == Some(v) || self.saved(row) == Some(v)
    }

    pub(super) fn engine(&self) -> &Settings {
        &self.engine
    }

    pub(super) fn locked_rows(&self) -> &IdSet {
        &self.locked
    }

    pub(super) fn pipeline(&self) -> Option<&PipelineBase> {
        self.base.as_ref()
    }

    pub(super) fn raw_fields(&self) -> bool {
        self.engine.is_on(SettingId::RawTweaks)
    }

    pub(super) fn medals(&self) -> usize {
        self.achievements.filtered_count(self.filter)
    }

    pub(super) fn medal(&self, i: usize) -> Option<&AchievementRowView> {
        self.achievements.filtered_nth(self.filter, i)
    }

    /// The value of a row, as its place among its choices; `None` for one the row has no choice for, and for a
    /// row without choices.
    pub(super) fn value(&self, row: Row) -> Option<u16> {
        let at = |i: Option<usize>| i.and_then(|i| u16::try_from(i).ok());
        let notices = &self.achievements.settings;
        match row {
            Row::Engine(id) => self.engine.known(id),
            Row::Own(i) => at(words::own_words(&OWN[i]).iter().position(|word| *word == self.own[i])),
            Row::Notice(notice) => Some(match notice {
                Notice::Toasts => at(TOASTS.iter().position(|mode| *mode == notices.toasts))?,
                Notice::Position => at(POSITIONS.iter().position(|place| *place == notices.position))?,
                Notice::Volume => u16::from(notices.volume.min(100)) / 10,
                Notice::Sound => u16::from(notices.sound),
                Notice::Progress => u16::from(notices.progress_toasts),
                Notice::HideSecrets => u16::from(notices.hide_secrets),
                Notice::Filter => at(FILTERS.iter().position(|filter| *filter == self.filter))?,
            }),
            Row::Medal(_) | Row::Bind(_) | Row::Press(_) | Row::Tune(_) | Row::Bench(_) | Row::Mod(_) => None,
        }
    }

    /// The value a change of `row` can go back to. A row nobody chose a value for may show the title's own or the
    /// engine's: it goes back to no choice, for written in the file what it shows would be the player's.
    pub(super) fn before(&self, row: Row) -> Option<u16> {
        let usual = self.default_of(row);
        let nobodys = matches!(row, Row::Engine(id) if unchosen(id)) && saved::value_or(&self.file, row, usual) == usual;
        if nobodys { usual } else { self.value(row) }
    }

    /// The value a row runs with: this start's where a change waits for the next one.
    pub(super) fn running(&self, row: Row) -> Option<u16> {
        match row {
            Row::Engine(id) => self.running.applied().known(id),
            Row::Own(i) if OWN[i].when == OwnWhen::Live => self.value(row),
            Row::Own(i) => words::own_words(&OWN[i]).iter().position(|word| *word == self.own_running[i]).and_then(|i| u16::try_from(i).ok()),
            _ => self.value(row),
        }
    }

    /// Whether the saved value of `row` waits for the next start.
    pub(super) fn pending(&self, row: Row) -> bool {
        match row {
            Row::Engine(id) => self.engine.known(id) != self.running.applied().known(id),
            Row::Own(i) => OWN[i].when != OwnWhen::Live && self.own[i] != self.own_running[i],
            _ => false,
        }
    }

    /// The choices of a row in the order the player goes through them, without the words that are not offered
    /// ([`offered`]) unless one of them is what the row has now.
    pub(super) fn launcher_only(&self, row: Row) -> bool {
        match row {
            Row::Engine(id) => self.launch_only.contains(id),
            Row::Own(i) => crate::settings::vi_limits().is_some() && OWN[i].when == OwnWhen::Restart,
            _ => false,
        }
    }

    pub(super) fn choices(&self, row: Row) -> Vec<u16> {
        if row == Row::Engine(SettingId::StreamlineFg) && let Some(limits) = crate::settings::vi_limits() {
            return (3u16..=6).filter(|&i| limits[usize::from(i)] >= 2).collect();
        }
        let mut list = self.every_choice(row);
        if let Some((section, key)) = saved::place(row) {
            list.retain(|&v| saved::word(row, v).is_none_or(|word| offered::word(section, key, word)) || self.has(row, v));
        }
        list
    }

    /// A list of figures the table does not have in order is put in it, and the places for saved presets without one
    /// are left out.
    fn every_choice(&self, row: Row) -> Vec<u16> {
        let all = |n: usize| (0..u16::try_from(n).unwrap_or(u16::MAX)).collect::<Vec<u16>>();
        match row {
            Row::Engine(SettingId::GraphicsPreset) => {
                let mut list = all(SettingId::GraphicsPreset.spec().options.len());
                list.retain(|&v| v.checked_sub(value::PRESET_FIRST_SAVED).is_none_or(|slot| self.presets.get(usize::from(slot)).is_some_and(Option::is_some)));
                list
            }
            Row::Engine(id) => {
                let options = id.spec().options;
                let mut list = all(options.len());
                let figures: Option<Vec<f64>> = options.iter().map(|text| text.parse().ok()).collect();
                if let Some(figures) = figures {
                    list.sort_by(|a, b| figures[usize::from(*a)].total_cmp(&figures[usize::from(*b)]));
                }
                list
            }
            Row::Own(i) => all(words::own_words(&OWN[i]).len()),
            Row::Notice(notice) => all(match notice {
                Notice::Toasts => TOASTS.len(),
                Notice::Position => POSITIONS.len(),
                Notice::Volume => usize::from(VOLUME_STEPS),
                Notice::Filter => FILTERS.len(),
                Notice::Sound | Notice::Progress | Notice::HideSecrets => 2,
            }),
            Row::Medal(_) | Row::Bind(_) | Row::Press(_) | Row::Tune(_) | Row::Bench(_) | Row::Mod(_) => Vec::new(),
        }
    }

    /// A value of `row` in words; `None` is the one its table has no choice for.
    pub(super) fn text(&self, row: Row, v: Option<u16>) -> String {
        let on = |v: u16| words::t(if v == value::ON { "menu.choice.on" } else { "menu.choice.off" }).to_owned();
        match (row, v) {
            (Row::Engine(id), None) => {
                self.custom.get(id.index()).cloned().flatten().unwrap_or_else(|| words::t("menu.choice.custom").to_owned())
            }
            (Row::Engine(SettingId::GraphicsPreset), Some(v)) if v >= value::PRESET_FIRST_SAVED => {
                let slot = usize::from(v - value::PRESET_FIRST_SAVED);
                self.presets.get(slot).cloned().flatten().unwrap_or_else(|| words::say("menu.value.saved_preset", &[&(slot + 1)]))
            }
            (Row::Engine(SettingId::StreamlineFg), Some(v)) if crate::settings::vi_limits().is_some() =>
                ["Auto", "Off", "DLSS", "DLSS", "FSR", "XeSS", "Lemon"].get(usize::from(v)).unwrap_or(&"Auto").to_string(),
            (Row::Engine(id), Some(v)) => {
                let text = id.spec().options.get(usize::from(v)).copied().unwrap_or_default();
                let said = words::engine_choice(id, text);
                match self.output {
                    (w, h) if id == SettingId::Resolution && v == 0 && w > 0 => format!("{said}  \u{00B7}  {w}x{h}"),
                    _ => said,
                }
            }
            (Row::Own(i), v) => {
                let word = v.and_then(|v| words::own_words(&OWN[i]).get(usize::from(v)).copied()).unwrap_or(self.own[i]);
                words::own_choice(&OWN[i], word)
            }
            (Row::Notice(notice), Some(v)) => match notice {
                Notice::Toasts => words::t(["menu.choice.auto", "menu.choice.on", "menu.choice.off"][usize::from(v.min(2))]).to_owned(),
                Notice::Position => words::t(
                    ["menu.choice.top_center", "menu.choice.bottom_center", "menu.choice.top_right", "menu.choice.bottom_right"][usize::from(v.min(3))],
                )
                .to_owned(),
                Notice::Volume => format!("{}%", v * 10),
                Notice::Filter => words::t(["menu.choice.all", "menu.choice.unlocked", "menu.choice.locked"][usize::from(v.min(2))]).to_owned(),
                Notice::Sound | Notice::Progress | Notice::HideSecrets => on(v),
            },
            (Row::Bind(i), _) => words::keys(&rebind::binds().get(i).map(|key| rebind::keys_of(key)).unwrap_or_default()),
            _ => String::new(),
        }
    }

    /// The value a row has when nobody chooses one.
    pub(super) fn default_of(&self, row: Row) -> Option<u16> {
        match row {
            // Not values of their own: a set of the others, and a switch of this menu.
            Row::Engine(SettingId::GraphicsPreset | SettingId::RawTweaks) => None,
            // Its "default" is read back as no cap: the reset has nothing to do where there is none.
            Row::Engine(SettingId::VramLimit) => saved::of_word(row, "off"),
            Row::Engine(id) => Some(id.spec().default),
            Row::Own(i) => words::own_words(&OWN[i]).iter().position(|word| *word == OWN[i].default).and_then(|i| u16::try_from(i).ok()),
            Row::Notice(notice) => {
                let usual = AchievementSettingsView::default();
                Some(match notice {
                    Notice::Volume => u16::from(usual.volume) / 10,
                    Notice::Sound => u16::from(usual.sound),
                    Notice::Progress => u16::from(usual.progress_toasts),
                    Notice::HideSecrets => u16::from(usual.hide_secrets),
                    Notice::Toasts | Notice::Position | Notice::Filter => 0,
                })
            }
            Row::Medal(_) | Row::Bind(_) | Row::Press(_) | Row::Tune(_) | Row::Bench(_) | Row::Mod(_) => None,
        }
    }

    pub(super) fn lock(&self, row: Row) -> Option<Lock> {
        match row {
            Row::Engine(id) => self.locks[id.index()].map(Lock::Reason),
            Row::Own(i) if own::locked(OWN[i].key) => Some(Lock::Variable(OWN[i].env.unwrap_or_default())),
            _ => None,
        }
    }

    /// What keeps `row` from `v`: its own lock, or that of another option the engine would have to change with it, for
    /// it refuses both then.
    pub(super) fn lock_for(&self, row: Row, v: u16) -> Option<Lock> {
        use SettingId::{FrameWarp, Reflex, RrRaw, RtQuality, Upscaler};
        let now = |id: SettingId| self.engine.known(id);
        let changes = |id: SettingId, it_does: bool| self.lock(Row::Engine(id)).filter(|_| it_does);
        self.lock(row).or_else(|| match row {
            Row::Engine(RrRaw) if v == value::ON => {
                changes(Upscaler, now(Upscaler) != Some(value::UPSCALER_DLSS_RR)).or_else(|| changes(RtQuality, now(RtQuality) == Some(value::RT_STOCK)))
            }
            Row::Engine(Reflex) => changes(FrameWarp, (v == WARP) != (now(FrameWarp) == Some(value::ON))),
            _ => None,
        })
    }

    /// When choosing `v` for `row` would be in force.
    pub(super) fn timing(&self, row: Row, v: u16) -> When {
        match row {
            // Its hook goes in at the start, and only when it is wanted then.
            Row::Engine(SettingId::VehicleAutoCenter) if v != 0 && !crate::vehicle::auto_center_hook_active() => When::Start,
            Row::Engine(id) => timing_for(id, v),
            Row::Own(i) => match OWN[i].when {
                OwnWhen::Live => When::Now,
                OwnWhen::FrameReset => When::Reset,
                OwnWhen::Restart => When::Start,
            },
            _ => When::Now,
        }
    }

    // ---- Changing -----------------------------------------------------------------

    /// Gives `row` the value `v`, in force as soon as it can be, and saves it. [`Held::read`] afterwards.
    pub(super) fn apply(&mut self, row: Row, v: u16) -> Result<When, Failure> {
        if self.launcher_only(row) || (crate::settings::vi_limits().is_some() && self.timing(row, v) == When::Start) {
            return Err(Failure::Refused);
        }
        match row {
            Row::Engine(id) => {
                let told = self.timing(row, v);
                let done = self.preview(id, v)?;
                let when = if told == When::Start { told } else { done };
                self.save(id, v, when)?;
                if is_a_set(row) {
                    let before = self.file.clone();
                    self.note_rewritten();
                    self.leave_governed(&before);
                }
                Ok(when)
            }
            Row::Own(i) => {
                let word = *words::own_words(&OWN[i]).get(usize::from(v)).ok_or(Failure::Refused)?;
                match own::set_saved(OWN[i].key, word) {
                    Ok(true) => {}
                    Ok(false) => return Err(Failure::Refused),
                    Err(_) => return Err(Failure::NotSaved),
                }
                if is_a_set(row) || presets::GOVERNING.contains(&OWN[i].key) {
                    self.note_rewritten();
                }
                Ok(self.timing(row, v))
            }
            Row::Notice(Notice::Filter) => {
                self.filter = *FILTERS.get(usize::from(v)).ok_or(Failure::Refused)?;
                Ok(When::Now)
            }
            Row::Notice(notice) => {
                let mut to = self.achievements.settings;
                match notice {
                    Notice::Toasts => to.toasts = *TOASTS.get(usize::from(v)).ok_or(Failure::Refused)?,
                    Notice::Position => to.position = *POSITIONS.get(usize::from(v)).ok_or(Failure::Refused)?,
                    Notice::Volume => to.volume = (v.min(VOLUME_STEPS - 1) * 10) as u8,
                    Notice::Sound => to.sound = v == value::ON,
                    Notice::Progress => to.progress_toasts = v == value::ON,
                    Notice::HideSecrets | Notice::Filter => to.hide_secrets = v == value::ON,
                }
                OverlaySettings.set_achievement_settings(to).map_err(|_| Failure::NotSaved)?;
                self.achievements.settings = to;
                Ok(When::Now)
            }
            Row::Medal(_) | Row::Bind(_) | Row::Press(_) | Row::Tune(_) | Row::Bench(_) | Row::Mod(_) => Err(Failure::Refused),
        }
    }

    /// Puts `v` in force without saving it: what one tries before keeping it.
    pub(super) fn preview(&mut self, id: SettingId, v: u16) -> Result<When, Failure> {
        let when = OverlaySettings.apply_live_setting(id, v, OverlaySettings.timing(id)).map_err(|_| Failure::Refused)?;
        self.engine.set(id, v);
        Ok(when)
    }

    fn save(&mut self, id: SettingId, v: u16, when: When) -> Result<(), Failure> {
        self.rewritten.remove(id);
        if when == When::Start {
            self.waiting.insert(id);
        } else {
            self.waiting.remove(id);
            self.running.mark_applied(id, v);
        }
        OverlaySettings.persist_setting(id, v).map_err(|_| Failure::NotSaved)
    }

    /// The engine's usual keys for everything, and the values of `rows`.
    pub(super) fn reset_controls(&mut self, rows: &[Row]) -> Result<(), Failure> {
        set_profile(Profile::Modern).map_err(|_| Failure::NotSaved)?;
        for &row in rows {
            if let Some(v) = self.default_of(row).filter(|v| self.lock(row).is_none() && self.value(row) != Some(*v)) {
                self.apply(row, v)?;
            }
        }
        Ok(())
    }
}
