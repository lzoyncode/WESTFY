//! Mix: songs of a playlist go over into each other in time. What the listener chooses is kept on
//! this computer, by playlist and pair of songs; tempo, key and beats come from Spotify.
use super::*;
use rustify_core::mix::{plan, Beatmatch, FxStyle, Grid, LoopStyle, Preset, Song, Tempo, Transition};
use rustify_player::{Blend, Curve, EqBlend, FilterBlend, VolumeBlend};

/// Height a transition takes under its song.
pub const GAP: f32 = 36.;
/// Beats and waveforms are only needed around what plays and what is edited.
const MAX_GRIDS: usize = 8;
const RETRY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Mix {
    pub on: bool,
    /// Transitions somebody chose, by [`pair`]. All others are automatic.
    pub pairs: HashMap<String, Transition>,
}
pub(crate) fn pair(a: &str, b: &str) -> String {
    format!("{a} {b}")
}
pub enum Loaded {
    Tempos(Option<HashMap<String, Tempo>>),
    Grid(String, Option<Grid>),
}
pub(crate) enum MixAction {
    Close,
    Panel(Pane),
    ExpandPlayer,
    FullScreen,
    ChangeSkin(Skin),
    Switch(String, Box<[Track; 2]>),
    Toggle(String),
    Shuffle,
    ShuffleList(String, String, Vec<Track>, usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Audition {
    Open,
    Listen,
    Edit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CurveKind {
    Volume,
    Eq,
    Filter,
}

#[derive(Clone, Copy)]
pub(crate) struct PendingAudition {
    pub(crate) started: f64,
    pub(crate) deadline: f64,
    pub(crate) ring: bool,
    pub(crate) request: Audition,
}

pub(crate) struct CurveDrag {
    pub(crate) kind: CurveKind,
    pub(crate) lane: usize,
    pub(crate) index: usize,
    pub(crate) previous: Option<Transition>,
    pub(crate) curve: Curve,
    pub(crate) offset: Vec2,
    pub(crate) moved: bool,
}

pub(crate) struct Editor {
    pub(crate) list: String,
    pub(crate) songs: [Track; 2],
    pub(crate) opened: f64,
    pub(crate) closing: Option<f64>,
    /// Whether the editor fills the page like Spotify's expanded panel.
    pub(crate) expanded: bool,
    /// What is stored for the pair when the editor opened.
    pub(crate) saved: Option<Transition>,
    /// What the controls currently show. `None` means Auto.
    pub(crate) draft: Option<Transition>,
    pub(crate) undo: Vec<Option<Transition>>,
    pub(crate) redo: Vec<Option<Transition>>,
    pub(crate) custom: Option<Transition>,
    pub(crate) audition: Option<Audition>,
    pub(crate) dragging: Option<(usize, Option<Transition>)>,
    pub(crate) curve_drag: Option<CurveDrag>,
    pub(crate) editing_curve: Option<CurveKind>,
    pub(crate) hover_curve: Option<CurveKind>,
    pub(crate) pending: Option<PendingAudition>,
    pub(crate) nudge: Option<(usize, f64, u64)>,
    pub(crate) preset_offset: f32,
    pub(crate) reveal_preset: bool,
}

impl Editor {
    pub(crate) fn new(list: String, songs: [Track; 2], saved: Option<Transition>, now: f64, expanded: bool) -> Self {
        Self {
            list, songs, opened: now, closing: None, expanded, saved, draft: saved,
            undo: Vec::new(), redo: Vec::new(), custom: saved.filter(|t| t.preset.is_none()),
            audition: css::spotify().then_some(Audition::Open), dragging: None,
            curve_drag: None, editing_curve: None, hover_curve: None, pending: None,
            preset_offset: 0., reveal_preset: true, nudge: None,
        }
    }

    pub(crate) fn is_dragging(&self) -> bool {
        self.dragging.is_some() || self.curve_drag.is_some()
    }

    fn remember_draft(&mut self) {
        if let Some(t) = self.draft.filter(|t| t.preset.is_none()) {
            self.custom = Some(t);
        }
        self.reveal_preset = true;
    }

    pub(crate) fn changed(&mut self) {
        self.remember_draft();
        self.pending = None;
        self.audition = Some(Audition::Edit);
    }

    /// Commit a curve drag: Spotify waits two seconds with a ring on the
    /// preview button before playing the edited transition.
    fn curve_changed(&mut self, now: f64) {
        self.remember_draft();
        self.audition = None;
        self.pending = Some(PendingAudition {
            started: now,
            deadline: now + 2.,
            ring: true,
            request: Audition::Edit,
        });
    }

    fn defer_changed(&mut self, now: f64) {
        self.remember_draft();
        self.audition = None;
        self.pending = Some(PendingAudition {
            started: now,
            deadline: now + 0.2,
            ring: false,
            request: Audition::Edit,
        });
    }

    /// Ends a pointer drag: records one undo step and only now lets the
    /// sounding transition follow the new draft.
    pub(crate) fn end_drag(&mut self, now: f64) {
        if let Some((_, previous)) = self.dragging.take() {
            if previous != self.draft {
                self.record(previous);
            }
            self.defer_changed(now);
            return;
        }
        if let Some(drag) = self.curve_drag.take() {
            if drag.moved && drag.previous != self.draft {
                self.record(drag.previous);
                self.curve_changed(now);
            }
        }
    }

    pub(crate) fn record(&mut self, previous: Option<Transition>) {
        self.nudge = None;
        if previous == self.draft {
            return;
        }
        if self.undo.len() == 250 {
            self.undo.remove(0);
        }
        self.undo.push(previous);
        self.redo.clear();
    }

    pub(crate) fn change(&mut self, next: Option<Transition>) {
        if self.draft != next {
            let previous = self.draft;
            self.draft = next;
            self.record(previous);
            self.changed();
        }
    }

    pub(crate) fn history(&mut self, redo: bool) {
        if self.is_dragging() {
            return;
        }
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(next) = from.pop() {
            self.nudge = None;
            to.push(self.draft);
            self.draft = next;
            self.changed();
        }
    }
}
pub struct Mixer {
    pub(crate) tempos: HashMap<String, Tempo>,
    /// What tempos were asked for, by list and length.
    asked: HashSet<(String, usize)>,
    pub(crate) grids: HashMap<String, Option<Arc<Grid>>>,
    pub(crate) retry: Option<Instant>,
    /// Context, both songs and the transition the player knows about.
    pub sent: Option<(String, [String; 2], Blend)>,
    pub(crate) editor: Option<Editor>,
    pub(crate) confirm: Option<MixAction>,
    pub(crate) panel_width: Option<f32>,
    /// Wakes the app while there is something to plan, see [`App::woken`].
    ticking: Option<tokio::task::JoinHandle<()>>,
    /// A channel of its own, because a minimized window reads no other events.
    pub(crate) tx: mpsc::Sender<Loaded>,
    pub(crate) rx: mpsc::Receiver<Loaded>,
}
impl Default for Mixer {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tempos: HashMap::new(), asked: HashSet::new(), grids: HashMap::new(), retry: None, sent: None, editor: None, confirm: None, panel_width: None, ticking: None, tx, rx }
    }
}
impl Drop for Mixer {
    fn drop(&mut self) {
        if let Some(t) = self.ticking.take() {
            t.abort()
        }
    }
}
/// Loudness of the song that leaves (0) or comes (1) when `u` of the transition is over.
fn gain(which: usize, volume: VolumeBlend, u: f32) -> f32 {
    let p = u.clamp(0., 1.);
    let u = if which == 0 { 1. - p } else { p };
    let smooth = |x: f32| x * x * (3. - 2. * x);
    match volume {
        VolumeBlend::Smooth => (u * std::f32::consts::FRAC_PI_2).sin(),
        VolumeBlend::Linear => u,
        VolumeBlend::Overlap => (u * 3.).min(1.),
        VolumeBlend::Cut => (u >= 0.5) as u8 as f32,
        VolumeBlend::FadeInFadeOut => smooth(u),
        VolumeBlend::CutInFadeOut => {
            if which == 0 { 1. - smooth(p) } else { (3. * p).min(1.) }
        }
        VolumeBlend::FadeInCutOut => {
            if which == 0 { 1. - ((p - 0.66) / 0.34).clamp(0., 1.) } else { smooth(p) }
        }
        VolumeBlend::FadeInFastOut => {
            if which == 0 { u.powf(1.5) } else { p * p }
        }
        VolumeBlend::SlowInFastOut => {
            if which == 0 { u.sqrt() } else { p * p }
        }
        VolumeBlend::Switcheroo => u.powi(4),
    }
}

/// Name Spotify shows for a transition, `Auto` when nothing is stored for the pair.
pub fn transition_name(t: Option<&Transition>) -> &'static str {
    match t {
        None => "Auto",
        Some(t) => match t.preset {
            Some(preset) => preset.label(),
            None => "Custom",
        },
    }
}
/// The key of a song on the Camelot wheel, in the color of its place there.
pub fn key_chip(ui: &mut Ui, a: Rect, t: &Tempo) {
    if t.key.is_empty() {
        return;
    }
    let place = t.key.trim_end_matches(['A', 'B']).parse::<f32>().unwrap_or(0.);
    let color = t.color.map_or_else(|| Color::from_hsv(place / 12., 0.45, 1.), Color::hex);
    let b = sub(a, 0., (a.height() - 17.) * 0.5, ui.ctx.measure(&t.key, 11., Weight::Bold).x + 10., 17.);
    ui.painter().fill(b, 4., color);
    let l = ui.layout_text(&t.key, &TextStyle::new(11.).weight(Weight::Bold));
    ui.painter().text(b.center() - l.size * 0.5, &l, Color::BLACK)
}

/// The record-shaped transport on mixed playlists in the Spotify skin.
pub fn mix_play(ui: &mut Ui, a: Rect, playing: bool, loading: bool) -> bool {
    let (r, h) = hit(ui, "context", a, if playing { tr("Pause") } else { tr("Play") });
    let b = a.expand(1.45 * h - 2.8 * press(ui, &r));
    let mut p = ui.painter();
    p.shadow(b, Corner::Capsule, 12., Color::black(0.35));
    p.fill(b, Corner::Capsule, accent_color());
    p.fill(b.shrink(3.), Corner::Capsule, Color::BLACK);
    p.gradient(b.shrink(5.), Corner::Capsule, Color::hex(0x282828), Color::hex(0x737373), vec2(0.4, 1.));
    p.stroke(b.shrink(5.), Corner::Capsule, 1., Color::white(0.6));
    if loading {
        ui.in_rect(r.id.with("wait"), b.shrink(14.), |ui| {
            ui.add(Spinner::new().size(28.).color(WHITE));
        });
    } else {
        p.icon(b.center(), b.width() * 0.45, if playing { Icon::Pause } else { Icon::Play }, WHITE);
    }
    r.clicked()
}

fn mix_button(ui: &mut Ui, a: Rect, on: bool) -> bool {
    let (r, h) = hit(ui, "mix", a, tr("Mix"));
    let b = a.expand(0.7 * h - 1.7 * press(ui, &r));
    let mut p = ui.painter();
    p.fill(b, Corner::Capsule, Color::white(0.1 + 0.08 * h));
    if on {
        p.stroke(b.expand(1.), Corner::Capsule, 3., Color::white(0.14));
        p.stroke(b.shrink(2.), Corner::Capsule, 2., Color::white(0.68));
    }
    for (dx, dy) in [(16., -2.), (21., 3.), (26., -4.)] {
        let x = b.left() + dx;
        p.line(vec2(x, b.center().y - 7.), vec2(x, b.center().y + 7.), 1.2, WHITE);
        p.fill(Rect::from_center_size(vec2(x, b.center().y + dy), vec2(4., 2.)), 0.5, WHITE);
    }
    center(ui, sub(b, 23., 0., b.width() - 23., b.height()), tr("Mix"), 14., Weight::Semibold, WHITE);
    r.clicked()
}

impl Desk {
    pub fn mixes(&self, list: &str) -> bool {
        self.extra.mixes.get(list).is_some_and(|m| m.on)
    }
    pub fn toggle_mix(&mut self, list: &str) {
        let m = self.extra.mixes.entry(list.into()).or_default();
        m.on ^= true;
        let on = m.on;
        if on {
            // Mixed playlists play in their own order, as Spotify does when Mix is turned on.
            self.player.set_shuffle(false);
            self.extra.playlist_sort.insert(list.into(), PlaylistSortSetting::new(PlaylistSort::Custom));
        } else if self.local.context_uri == list {
            if let (Some((from, _)), Some(to)) = (&self.local.mixing_from, &self.local.now_playing) {
                self.player.send(PlayerCommand::EditMix {
                    context_uri: list.into(),
                    songs: [(from.clone(), 0), (to.uri.clone(), to.duration_ms)],
                    blend: None,
                    audition: false,
                });
            }
        }
        self.save()
    }
    pub fn tempo(&self, uri: &str) -> Option<&Tempo> {
        self.mixer.tempos.get(uri)
    }
    pub(crate) fn chosen(&self, list: &str, a: &str, b: &str) -> Option<Transition> {
        self.extra.mixes.get(list)?.pairs.get(&pair(a, b)).copied()
    }
    /// Stores the editor draft for its pair, or removes the stored transition for Auto.
    pub(crate) fn commit_mix_draft(&mut self, e: &mut Editor) {
        let pairs = &mut self.extra.mixes.entry(e.list.clone()).or_default().pairs;
        let key = pair(&e.songs[0].uri, &e.songs[1].uri);
        match e.draft {
            Some(t) => { pairs.insert(key, t); }
            None => { pairs.remove(&key); }
        }
        e.saved = e.draft;
        self.save();
    }
    /// Whether the editor is showing this pair of songs.
    pub(crate) fn editing_pair(&self, list: &str, a: &str, b: &str) -> bool {
        self.mixer.editor.as_ref().is_some_and(|e| e.closing.is_none() && e.list == list && e.songs[0].uri == a && e.songs[1].uri == b)
    }
    /// Asks once for the tempos of the `len` songs of `list`, and again some time after a failure.
    pub fn want_tempos<'a>(&mut self, list: &str, len: usize, uris: impl Iterator<Item = &'a str>) {
        let m = &mut self.mixer;
        if m.asked.iter().any(|(l, n)| l == list && *n == len) || m.retry.is_some_and(|at| at.elapsed() < RETRY) {
            return;
        }
        m.asked.insert((list.into(), len));
        let missing: HashSet<&str> = uris.filter(|u| u.starts_with("spotify:track:") && !m.tempos.contains_key(*u)).collect();
        if !missing.is_empty() {
            self.jobs.tempos(missing.into_iter().map(String::from).collect(), m.tx.clone())
        }
    }
    pub(crate) fn grid(&mut self, uri: &str) -> Option<Arc<Grid>> {
        if let Some(grid) = self.mixer.grids.get(uri) {
            return grid.clone();
        }
        if !uri.starts_with("spotify:track:") || self.mixer.retry.is_some_and(|at| at.elapsed() < RETRY) {
            return None;
        }
        let m = &mut self.mixer;
        if m.grids.len() >= MAX_GRIDS {
            let (sent, editor) = (&m.sent, &m.editor);
            m.grids.retain(|u, _| sent.as_ref().is_some_and(|s| s.1.contains(u)) || editor.as_ref().is_some_and(|e| e.songs.iter().any(|t| t.uri == *u)))
        }
        m.grids.insert(uri.into(), None);
        self.jobs.grid(uri.into(), m.tx.clone());
        None
    }
    pub(crate) fn blend(&mut self, list: &str, [a, b]: [&Track; 2]) -> Option<Blend> {
        let chosen = if self.editing_pair(list, &a.uri, &b.uri) {
            self.mixer.editor.as_ref().and_then(|e| e.draft)
        } else {
            self.chosen(list, &a.uri, &b.uri)
        };
        self.planned([a, b], chosen.as_ref())
    }
    pub(crate) fn send_mix_edit(&mut self, e: &Editor, audition: bool) {
        let transition = if audition { e.draft } else { e.saved };
        let blend = self.planned(e.songs.each_ref(), transition.as_ref());
        self.player.send(PlayerCommand::EditMix {
            context_uri: e.list.clone(),
            songs: e.songs.each_ref().map(|t| (t.uri.clone(), t.duration_ms)),
            blend,
            audition,
        });
    }
    pub(crate) fn planned(&mut self, [a, b]: [&Track; 2], chosen: Option<&Transition>) -> Option<Blend> {
        let grids = [a, b].map(|t| self.grid(&t.uri));
        let song = |t: &Track, n: usize| Song {
            duration_ms: t.duration_ms,
            bpm: self.tempo(&t.uri).map_or(0., |t| t.bpm),
            grid: grids[n].as_deref().filter(|g| !g.beats.is_empty()),
        };
        plan(&song(a, 0), &song(b, 1), chosen)
    }
    /// Tells the player how the current song goes over into the next. Also runs while the window
    /// is minimized.
    pub fn mix_tick(&mut self) {
        while let Ok(loaded) = self.mixer.rx.try_recv() {
            let m = &mut self.mixer;
            match loaded {
                Loaded::Tempos(Some(all)) => m.tempos.extend(all),
                Loaded::Tempos(None) => {
                    m.asked.clear();
                    m.retry = Some(Instant::now())
                }
                Loaded::Grid(uri, Some(grid)) => {
                    m.grids.insert(uri, Some(Arc::new(grid)));
                }
                Loaded::Grid(uri, None) => {
                    m.grids.remove(&uri);
                    m.retry = Some(Instant::now())
                }
            }
        }
        // Keep the pair open in the editor ready, even when it is not next in playback.
        if let Some([a, b]) = self.mixer.editor.as_ref().filter(|e| e.closing.is_none()).map(|e| [e.songs[0].uri.clone(), e.songs[1].uri.clone()]) {
            let key = format!("pair:{a}:{b}");
            self.want_tempos(&key, 2, [a.as_str(), b.as_str()].into_iter());
            let _ = self.grid(&a);
            let _ = self.grid(&b);
        }
        let audio = self.local.clone();
        // The timer waits for the end of a song, which a mixed one never reaches.
        let whole = matches!(self.v.sleep, Some(SleepTimer::EndOfTrack { .. }));
        // Only the gaps visible in this playlist have transitions. A queued song,
        // autoplay or repeat wrapping to the first song gets its full duration.
        let next = audio.upcoming.iter().find(|i| i.track.is_playable())
            .filter(|i| matches!(i.source, rustify_player::UpcomingSource::Context(n) if n == audio.context_index + 1))
            .map(|i| &i.track);
        let next = audio.now_playing.as_ref().zip(next).filter(|_| !whole).filter(|(a, b)| self.mixes(&audio.context_uri) && mixable(a) && mixable(b));
        let context = &audio.context_uri;
        let blend = next.and_then(|(a, b)| {
            if self.tempo(&a.uri).is_none() || self.tempo(&b.uri).is_none() {
                let ahead = audio.upcoming.iter().map(|i| i.track.uri.as_str());
                self.want_tempos(&a.uri, audio.upcoming.len(), ahead.chain([a.uri.as_str()]))
            }
            Some(([a.uri.clone(), b.uri.clone()], self.blend(context, [a, b])?))
        });
        let known = self.mixer.sent.as_ref().map(|s| (&s.0, &s.1, &s.2));
        if known == blend.as_ref().map(|(songs, blend)| (context, songs, blend)) {
            return;
        }
        let blends = blend.iter().map(|([a, b], blend)| ((a.clone(), b.clone()), *blend)).collect();
        self.player.send(PlayerCommand::SetMix { context_uri: context.clone(), blends });
        self.mixer.sent = blend.map(|(songs, blend)| (context.clone(), songs, blend));
        let m = &mut self.mixer;
        if m.sent.is_none() {
            if let Some(t) = m.ticking.take() {
                t.abort()
            }
        } else if m.ticking.is_none() {
            m.ticking = Some(tokio::spawn(async {
                loop {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    crate::tray::wake()
                }
            }))
        }
    }

    // ----- in the playlist -----

    /// Turns Mix on and off, next to what else changes the whole list.
    pub fn mix_tools(&mut self, ui: &mut Ui, l: &PlaylistPage, own: bool) {
        let on = self.mixes(&l.uri);
        if !css::spotify() {
            let a = self.v.head_actions;
            let w = ui.ctx.measure(tr("Mix"), 14., Weight::Semibold).x + 51.;
            if pill(ui, "mix", sub(a, a.width() - w, 1., w, 36.), tr("Mix"), Some(Icon::Sliders), on) {
                self.toggle_mix(&l.uri)
            }
            return;
        }
        let a = row(ui, 32.);
        let mut x = 0.;
        for (n, (i, label, shown)) in [(Icon::Plus, tr("Add"), own), (Icon::Sliders, tr("Mix"), true), (Icon::Pencil, tr("Name & details"), own)].into_iter().enumerate() {
            if !shown {
                continue;
            }
            let w = ui.ctx.measure(label, 14., Weight::Semibold).x + 51.;
            let rect = sub(a, x, 0., w, 32.);
            let clicked = if n == 1 { mix_button(ui, rect, on) } else { pill(ui, ("tool", n), rect, label, Some(i), false) };
            if clicked {
                match n {
                    0 => {
                        self.v.focus_search = true;
                        self.go(Route::Search(String::new()))
                    }
                    1 => self.request_mix_action(MixAction::Toggle(l.uri.clone()), ui.ctx),
                    _ => self.popup(ui.ctx, menus::Menu::Edit { uri: l.uri.clone(), name: l.title.clone(), desc: l.description.clone(), folder: false }),
                }
            }
            x += w + 8.
        }
        ui.space(12.)
    }
    /// The transition between two rows of the table, `GAP` high.
    pub fn transition_chip(&mut self, ui: &mut Ui, id: Id, a: Rect, list: &str, [from, to]: [&Track; 2]) {
        if !a.intersects(&ui.clip) {
            return;
        }
        let editing = self.editing_pair(list, &from.uri, &to.uri);
        let stored = if editing {
            self.mixer.editor.as_ref().and_then(|e| e.draft)
        } else {
            self.chosen(list, &from.uri, &to.uri)
        };
        let available = mixable(from) && mixable(to);
        let label = tr(if available { transition_name(stored.as_ref()) } else { "Content cannot be mixed" });
        let w = ui.ctx.measure(label, 13.5, Weight::Medium).x + 42.;
        let b = sub(a, 0., 4., w, 28.);
        let line = |y: f32| sub(a, 19., y, 1., 3.5);
        ui.painter().fill(line(0.), 0., Color::white(0.1));
        ui.painter().fill(line(32.5), 0., Color::white(0.1));
        let (r, h) = hit(ui, id, b, &tf("Transition: {name}", &[("name", label)]));
        let bg = if editing { Color::WHITE } else { Color::white(0.1 + 0.07 * h) };
        ui.painter().fill(b, 8., bg);
        let c = if editing { Color::hex(0x121212) } else if available { text_color() } else { MUTED };
        ui.painter().icon(vec2(b.left() + 18., b.center().y), 15., if editing { Icon::Pencil } else { Icon::Transition }, c);
        let l = ui.layout_text(label, &TextStyle::new(13.5).weight(Weight::Medium));
        ui.painter().text(vec2(b.left() + 32., (b.center().y - l.size.y * 0.5).round()), &l, c);
        if !available && r.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::NotAllowed;
            tooltip(ui.ctx, r.id, b, label);
        }
        if r.clicked() && available {
            if self.remote_target().is_some() {
                ui.ctx.toast(Some(Icon::Info), tr("Not available while connected to this device"));
            } else if editing {
                self.request_mix_action(MixAction::Close, ui.ctx);
            } else {
                self.request_mix_action(MixAction::Switch(list.into(), Box::new([from.clone(), to.clone()])), ui.ctx);
            }
            ui.ctx.request_repaint();
        }
    }

    // ----- one transition -----

    pub fn editing_mix(&self) -> bool {
        self.mixer.editor.is_some()
    }
    pub fn mix_editor(&mut self, ctx: &mut Context) {
        if css::spotify() {
            return;
        }
        let Some(mut e) = self.mixer.editor.take() else { return };
        let t = match e.closing {
            Some(_) if self.extra.reduce => 0.,
            Some(at) => 1. - stage::phase(ctx.time, at, 0.2),
            None if self.extra.reduce => 1.,
            None => stage::phase(ctx.time, e.opened, 0.24),
        };
        if e.closing.is_some() && t <= 0.001 {
            return;
        }
        if t < 1. {
            ctx.request_repaint()
        }
        let screen = ctx.screen;
        let area = Rect::from_center_size(screen.center(), vec2((screen.width() - 48.).min(720.), (screen.height() - 32.).min(560.)));
        let scrim = ctx.layer(Id::new("mix-scrim"), Order::Modal);
        ctx.interact(Id::new("mix-block"), screen, screen, scrim, Sense::Click);
        ctx.painter(scrim, screen).fill(screen, 0., Color::black(0.5 * t));
        let mut close = e.closing.is_none() && (ctx.pressed_outside(area) || ctx.input.take_key(Key::Escape));
        ctx.clear_focus_list();
        Panel::new("mix-editor", area.scale_from_center(0.96 + 0.04 * t, 0.96 + 0.04 * t)).presence(t).order(Order::Popup).padding(24.).corner(26.).show(ctx, |ui| {
            ui.opacity = t;
            ui.enabled = e.closing.is_none();
            ui.spacing = 0.;
            close |= self.transition(ui, &mut e)
        });
        if close && e.closing.is_none() {
            self.player.send(PlayerCommand::StopMixPreview);
            e.closing = Some(ctx.time);
        }
        self.mixer.editor = Some(e)
    }
    /// The Glass modal editor. Returns whether it is done.
    fn transition(&mut self, ui: &mut Ui, e: &mut Editor) -> bool {
        let [a, b] = [&e.songs[0], &e.songs[1]];
        let head = row(ui, 40.);
        text(ui, sub(head, 0., 0., head.width() - 44., 34.), tr("Transition"), 22., Weight::Bold, WHITE);
        let close = icon(ui, "close", sub(head, head.width() - 34., 0., 34., 34.), Icon::Close, tr("Close"), false);
        let Some(blend) = self.planned([a, b], e.draft.as_ref()).or_else(|| self.planned([a, b], None)) else {
            state(ui, Icon::Warning, tr("These songs are too short to mix"), tr("They play one after the other"), None);
            return close;
        };
        for (n, song) in e.songs.iter().enumerate() {
            let lane = row(ui, 72.);
            let beats = self.lane(ui, lane, n, song, &blend);
            if beats != 0 {
                let mut moved = e.draft.unwrap_or_else(|| self.automatic(&blend));
                if let Some(start) = moved.start_ms[n] {
                    let bpm = self.tempo(&song.uri).map_or(120., |v| v.bpm.max(1.));
                    moved.start_ms[n] = Some(start.saturating_add_signed((f32::from(beats) * 60_000. / bpm) as i64));
                } else {
                    moved.shift[n] = moved.shift[n].saturating_add(beats);
                }
                moved.preset = None;
                // At the end of the song there is nowhere further to go.
                if self.planned([a, b], Some(&moved)).is_some_and(|p| (p.leave_ms, p.enter_ms) != (blend.leave_ms, blend.enter_ms)) {
                    e.draft = Some(moved)
                }
            }
            ui.space(8.)
        }
        ui.space(4.);
        let shown = transition_name(e.draft.as_ref());
        let choices: Vec<(&'static str, Option<Preset>)> = std::iter::once(("Auto", None)).chain(Preset::ALL.into_iter().map(|p| (p.label(), Some(p)))).collect();
        for chunk in choices.chunks(6) {
            let line = row(ui, 34.);
            let mut x = 0.;
            for (name, preset) in chunk.iter() {
                let label = tr(name);
                let w = ui.ctx.measure(label, 13., Weight::Semibold).x + 28.;
                if chip(ui, ("glass-preset", *name), sub(line, x, 0., w, 32.), label, 13., shown == *name) {
                    e.draft = preset.map(|p| p.transition());
                }
                x += w + 6.;
            }
        }
        ui.space(10.);
        let auto = self.automatic(&blend);
        let mut t = e.draft.unwrap_or(auto);
        let usual = t;
        let bars = [2, 4, 8, 16];
        let lengths = bars.map(|n| n.to_string());
        let mut n = bars.iter().position(|n| *n == t.bars).unwrap_or(2);
        setting(ui, tr("Length in bars"), &lengths.each_ref().map(String::as_str), &mut n);
        t.bars = bars[n];
        let volume_labels = ["Smooth crossfade", "Overlap", "Fade in fade out", "Cut in fade out", "Fade in cut out", "Center cut", "Crossfade", "Fade in fast out", "Slow in fast out", "Switcheroo"];
        let mut n = VolumeBlend::ALL.iter().position(|v| *v == t.volume).unwrap_or(0);
        setting(ui, tr("Volume"), &volume_labels.map(tr), &mut n);
        t.volume = VolumeBlend::ALL[n];
        let eq_labels = ["Center bass swap", "End bass swap", "Start bass swap", "3-band fade", "Quick bass cut", "Long bass cut", "Start fade out", "Bass fade out", "None"];
        let mut n = EqBlend::MENU.iter().position(|v| *v == t.eq).unwrap_or(8);
        setting(ui, tr("EQ"), &eq_labels.map(tr), &mut n);
        t.eq = EqBlend::MENU[n];
        let filter_labels = ["Low-pass filter out", "Low-pass filter in", "Low-pass filter in low-pass filter out", "Low-pass filter in high-pass filter out", "High-pass filter out", "High-pass filter in", "High-pass filter in high-pass filter out", "High-pass filter in low-pass filter out", "High-pass filter half out", "Noise out end", "None"];
        let mut n = FilterBlend::MENU.iter().position(|v| *v == t.filter).unwrap_or(10);
        setting(ui, tr("Filter"), &filter_labels.map(tr), &mut n);
        t.filter = FilterBlend::MENU[n];
        let beatmatch_labels = ["Auto", "On", "Off"];
        let mut n = match t.beatmatch { Beatmatch::Auto => 0, Beatmatch::On => 1, Beatmatch::Off => 2 };
        setting(ui, tr("Beatmatching"), &beatmatch_labels.map(tr), &mut n);
        t.beatmatch = match n { 0 => Beatmatch::Auto, 1 => Beatmatch::On, _ => Beatmatch::Off };
        if t != usual {
            t.preset = None;
            e.draft = Some(t);
        }
        ui.space(6.);
        let line = row(ui, 36.);
        let w = ui.ctx.measure(tr("Listen"), 14., Weight::Semibold).x + 58.;
        if pill(ui, "listen", sub(line, 0., 0., w, 36.), tr("Listen"), Some(Icon::Play), true) {
            if let Some(b) = self.planned([a, b], e.draft.as_ref()) {
                self.listen_pair(&e.songs, b)
            }
        }
        text(ui, sub(line, w + 16., 0., line.width() - w - 16., 36.), tr("Drag the waves to choose where the songs meet."), 13., Weight::Regular, MUTED);
        if e.draft != e.saved {
            if self.remote_target().is_none() {
                self.send_mix_edit(e, true);
            }
            self.commit_mix_draft(e);
        }
        close
    }
    /// What an automatic transition does, as a start for changes.
    pub(crate) fn automatic(&self, blend: &Blend) -> Transition {
        Transition {
            bars: match blend.bars {
                0 if blend.eq == EqBlend::BassSwap => 8,
                0 => 4,
                n => n,
            },
            volume: blend.volume,
            eq: blend.eq,
            filter: blend.filter,
            shift: [0; 2],
            start_ms: [None; 2],
            volume_out_curve: None,
            volume_in_curve: None,
            eq_out_curve: None,
            eq_in_curve: None,
            filter_out_curve: None,
            filter_in_curve: None,
            preset: None,
            effect: FxStyle::None,
            looping: LoopStyle::None,
            beatmatch: Beatmatch::Auto,
        }
    }
    /// Plays the last seconds before the transition, and then it.
    pub(crate) fn listen_pair(&self, songs: &[Track; 2], blend: Blend) {
        let songs = songs.each_ref().map(|song| (song.uri.clone(), song.duration_ms));
        self.player.send(PlayerCommand::PreviewMix { songs, blend });
    }
    /// One song around the transition: its waveform, beats and loudness. Returns how many beats it
    /// was dragged by.
    fn lane(&mut self, ui: &mut Ui, a: Rect, which: usize, song: &Track, blend: &Blend) -> i16 {
        let info = 168.;
        self.cover(ui, sub(a, 0., 12., 48., 48.), &song.art, false, Icon::Music);
        text(ui, sub(a, 58., 12., info - 66., 22.), &song.title, 14., Weight::Semibold, WHITE);
        let tempo = self.tempo(&song.uri).cloned();
        if let Some(t) = &tempo {
            let bpm = format!("{:.0} BPM", t.bpm);
            let w = ui.ctx.measure(&bpm, 12.5, Weight::Regular).x;
            text(ui, sub(a, 58., 36., w + 2., 20.), &bpm, 12.5, Weight::Regular, MUTED);
            if 58. + w + 36. < info {
                key_chip(ui, sub(a, 58. + w + 8., 36., 30., 20.), t)
            }
        }
        let b = Rect { min: vec2(a.left() + info, a.top()), max: a.max };
        let id = ui.make_id(("lane", which));
        let r = ui.interact(id, b, Sense::Drag);
        ui.ctx.focusable(id);
        if r.pressed {
            ui.ctx.set_focus(Some(id))
        }
        if let Some(n) = ui.access(id, rust_glass::accessibility::Role::Slider, b) {
            n.label(&song.title);
        }
        if r.hovered || r.held {
            ui.ctx.cursor = rust_glass::context::Cursor::ResizeHorizontal
        }
        // Half a transition before it, the transition, and half of one after it.
        let length = blend.length_ms as f32;
        let speed = if which == 1 { blend.speed } else { 1. };
        let start = [blend.leave_ms, blend.enter_ms][which] as f32;
        let x = |t: f32| b.left() + (t / length + 0.5) * 0.5 * b.width();
        let grid = self.grid(&song.uri);
        ui.painter().fill(b, 8., Color::white(0.05));
        ui.painter().fill(Rect { min: vec2(x(0.), b.top()), max: vec2(x(length), b.bottom()) }, 0., Color::white(0.06));
        let color = if which == 0 { text_color() } else { accent_color() };
        let heard = |t: f32| gain(which, blend.volume, t / length);
        if let Some(wave) = grid.as_ref().map(|g| &g.wave).filter(|w| !w.is_empty()) {
            let (step, n) = (3., (b.width() / 3.) as usize);
            let mut p = ui.painter();
            for i in 0..n {
                let t = ((i as f32 + 0.5) / n as f32 * 2. - 0.5) * length;
                let at = (start + t * speed) / song.duration_ms.max(1) as f32;
                if !(0. ..1.).contains(&at) {
                    continue;
                }
                let bands = wave[((at * wave.len() as f32) as usize).min(wave.len() - 1)];
                let tall = bands.into_iter().max().unwrap_or(0) as f32 / 255. * (b.height() - 16.);
                let bar = Rect::from_center_size(vec2(b.left() + (i as f32 + 0.5) * step, b.center().y), vec2(1.8, tall.max(2.)));
                p.fill(bar, 1., color.fade(0.2 + 0.7 * heard(t)))
            }
        }
        if let Some(g) = &grid {
            let ms = |t: f32| (start + t * speed).max(0.) as u32;
            let (from, to) = (g.beats.partition_point(|b| b.0 < ms(-0.5 * length)), g.beats.partition_point(|b| b.0 < ms(1.5 * length)));
            let mut p = ui.painter();
            for (at, first) in &g.beats[from..to] {
                let line = vec2(x((*at as f32 - start) / speed), b.bottom() - if *first { 12. } else { 6. });
                p.line(line, vec2(line.x, b.bottom()), 1., Color::white(if *first { 0.55 } else { 0.25 }))
            }
        }
        let y = |t: f32| b.bottom() - 6. - heard(t) * (b.height() - 12.);
        let mut last = vec2(b.left(), y(-0.5 * length));
        for i in 1..=48 {
            let t = (i as f32 / 24. - 0.5) * length;
            let next = vec2(x(t), y(t));
            ui.painter().line(last, next, 1.5, color);
            last = next
        }
        ui.focus_ring(id, b, 8.);
        // A beat is as far as the hand has to go for the next one.
        let beat = 60_000. / tempo.map_or(120., |t| t.bpm) / speed / length * 0.5 * b.width();
        let pulled = id.with("pulled");
        let mut far: f32 = if r.held { ui.ctx.get(pulled) } else { 0. };
        far += if r.held { r.delta.x } else { 0. };
        let beats = (far / beat).trunc();
        ui.ctx.set(pulled, far - beats * beat);
        let keys = if r.focused { ui.ctx.input.take_key(Key::Left) as i16 - ui.ctx.input.take_key(Key::Right) as i16 } else { 0 };
        keys - beats as i16
    }
}
pub(crate) fn mixable(track: &Track) -> bool {
    track.is_playable() && track.narration.is_none() && track.duration_ms >= 1250
        && (track.uri.starts_with("spotify:track:") || track.uri.starts_with("spotify:local:"))
}
/// A line with a few choices at its end.
fn setting(ui: &mut Ui, label: &str, choices: &[&str], on: &mut usize) {
    let a = row(ui, 40.);
    text(ui, sub(a, 0., 0., 168., 40.), label, 14., Weight::Medium, WHITE);
    let w = a.width() - 168.;
    ui.in_rect(label, sub(a, 168., 3., w, 34.), |ui| {
        ComboBox::new(on, choices).width(w).max_height(260.).show(ui);
    });
}

#[test]
fn a_transition_is_named_by_what_it_does() {
    assert_eq!(transition_name(None), "Auto");
    let t = Preset::Fade.transition();
    assert_eq!(transition_name(Some(&t)), "Fade");
    let mut t = t;
    t.preset = None;
    assert_eq!(transition_name(Some(&t)), "Custom");
    t.shift = [0, 4];
    assert_eq!(transition_name(Some(&t)), "Custom");
}
#[test]
fn songs_cross_in_the_middle() {
    for volume in VolumeBlend::ALL {
        assert_eq!((gain(0, volume, 0.), gain(1, volume, 1.)), (1., 1.), "{volume:?}");
        assert!((gain(0, volume, 0.) - gain(1, volume, 1.)).abs() < 0.001, "{volume:?}");
    }
    for volume in [VolumeBlend::Smooth, VolumeBlend::Linear, VolumeBlend::Cut] {
        assert!((gain(0, volume, 0.4999) - gain(1, volume, 0.5001)).abs() < 0.01, "{volume:?} is the same for both");
    }
}
