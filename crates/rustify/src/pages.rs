//! Pages: what a playlist, an album, a person or a search result looks like.
use super::*;
use changes::Change;
use library::{readable, Rows};
use menus::Menu;
use rust_glass::widgets::scroll::{restore_scroll_offset, scroll_offset, scroll_position, scroll_to, set_scroll_offset};
use std::hash::Hash;

/// Lines of a table get no longer than this on a very wide window.
const PAGE: f32 = 2200.;
/// Settings and other pages of text and switches.
const TEXT: f32 = 880.;
/// Height of a page head, which is also its cover.
const HEAD: f32 = 132.;
const TIGHT_HEAD: f32 = 112.;
/// Height of a compact card.
const ENTRY: f32 = 64.;
/// Below this width a page gives its covers up to keep names readable.
pub const TIGHT: f32 = 440.;
const SEARCH_FILTERS: &[&str] = &[
    "All",
    "Tracks",
    "Albums",
    "Playlists",
    "Profiles",
    "Artists",
    "Podcasts & Shows",
    "Audiobooks",
    "Authors",
];

/// What the head of a playlist, album, artist, song or podcast says.
pub struct Head<'a> {
    pub title: &'a str,
    /// Known facts only, so a missing year leaves no gap behind.
    pub facts: Vec<String>,
    pub text: String,
    pub art: &'a ImageSet,
    pub artists: &'a [ArtistRef],
    /// Account the playlist belongs to, when that is somebody else.
    pub owner: &'a str,
    pub owner_id: &'a str,
    pub round: bool,
    pub verified: bool,
    pub liked: bool,
    /// What saving this page stores. `None` when it cannot be saved.
    pub saves: Option<LibraryKind>,
    pub own: bool,
    /// Playlist page URI when this page can be downloaded for offline listening.
    pub download: Option<&'a str>,
    /// Album page URI for downloading its songs to the download folder.
    pub export_album: Option<&'a str>,
    pub rows: Rows<'a>,
}
impl<'a> Head<'a> {
    fn of(p: &'a Page) -> Option<Self> {
        let count = |n: u64, one: &str, many: &str| {
            let count = format_count(n);
            tf(if n == 1 { one } else { many }, &[("count", &count)])
        };
        let long = |ms: u64| if ms < 60_000 { String::new() } else { format_duration_long(ms) };
        let (name, uri, tracks) = p.playback()?;
        let mut h = Head {
            title: name,
            facts: Vec::new(),
            text: String::new(),
            art: match p {
                Page::List(l) => &l.art,
                Page::Album(a) => &a.art,
                Page::Artist(a) => &a.art,
                Page::Track(t) => &t.art,
                Page::Show(s, _) => &s.show.art,
                _ => return None,
            },
            artists: &[],
            owner: "",
            owner_id: "",
            round: false,
            verified: false,
            liked: false,
            saves: None,
            own: false,
            download: None,
            export_album: None,
            rows: Rows { name, uri, tracks, order: None, own: None, limit: usize::MAX, art: true },
        };
        match p {
            Page::List(l) => {
                h.liked = l.uri == LIKED;
                h.own = !h.liked && l.owner == "You";
                h.saves = (!h.liked && !h.own).then_some(LibraryKind::Playlist);
                h.download = Some(&l.uri);
                h.rows.own = h.own.then_some(l);
                h.text = strip_html(&l.description);
                if h.saves.is_some() && readable(&l.owner) && l.owner != "Unknown" {
                    h.owner = &l.owner;
                    h.owner_id = &l.owner_id
                }
                h.facts = vec![count(l.total_tracks, "{count} song", "{count} songs"), long(l.total_ms)];
            }
            Page::Album(a) => {
                h.artists = &a.artists;
                h.saves = Some(LibraryKind::Album);
                h.export_album = Some(&a.uri);
                h.rows.art = false;
                h.facts = vec![a.year.clone(), count(a.tracks.len() as u64, "{count} song", "{count} songs"), long(a.total_ms)];
            }
            Page::Artist(a) => {
                h.round = true;
                h.verified = a.verified;
                h.saves = Some(LibraryKind::Artist);
                h.facts = vec![
                    tf("{count} monthly listeners", &[("count", &format_count(a.monthly_listeners))]),
                    tf("{count} followers", &[("count", &format_count(a.followers))]),
                ];
            }
            Page::Track(t) => {
                h.artists = &t.artists;
                h.facts = vec![t.album.as_ref().map_or_else(String::new, |a| a.name.clone()), format_ms(t.duration_ms)];
            }
            Page::Show(s, _) => {
                let book = s.show.is_audiobook;
                h.saves = Some(if book { LibraryKind::Audiobook } else { LibraryKind::Show });
                h.text = strip_html(&s.show.description);
                h.facts = vec![
                    s.show.publisher.clone(),
                    if book {
                        count(s.total_episodes, "{count} chapter", "{count} chapters")
                    } else {
                        count(s.total_episodes, "{count} episode", "{count} episodes")
                    },
                ];
            }
            _ => (),
        }
        h.facts.retain(|f| !f.is_empty());
        if h.title.is_empty() {
            h.title = tr("Untitled");
        }
        Some(h)
    }
}
/// "2026-12-22T19:00:00Z" as "December 22", or with its `year`. Nothing for a date that is not one.
fn day(stamp: &str, year: bool) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let mut parts = stamp.split('T').next().unwrap_or_default().split('-');
    let y = parts.next().unwrap_or_default();
    let mut number = || parts.next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    let (m, d) = (number(), number());
    if !(1..=12).contains(&m) || d == 0 {
        return String::new();
    }
    if i18n::current() != Language::English {
        return if matches!(i18n::current(), Language::Spanish | Language::French) {
            if year {
                format!("{d:02}/{m:02}/{y}")
            } else {
                format!("{d:02}/{m:02}")
            }
        } else if year {
            format!("{d:02}.{m:02}.{y}")
        } else {
            format!("{d:02}.{m:02}")
        };
    }
    let month = MONTHS[m - 1];
    if year { format!("{month} {d}, {y}") } else { format!("{month} {d}") }
}
/// Compact cards next to each other.
fn columns(ui: &Ui) -> usize {
    (ui.available_width() / 310.).floor().clamp(2., 4.) as usize
}
fn is_liked(uri: &str) -> bool {
    uri == LIKED || uri == LIKED_SONGS_URI
}
/// The pointer is in the visible part of `a`, whichever widget there takes the press.
fn inside(ui: &Ui, a: Rect) -> bool {
    ui.ctx.input.pointer.is_some_and(|p| a.contains(p) && ui.clip.contains(p))
}
fn fallback(c: &Card) -> Icon {
    if is_liked(&c.uri) { Icon::Heart } else { Icon::Music }
}
/// The one entry that is playing now: the last play of the song, or else of the list it comes
/// from. An evening with one record leaves both in the history many times over.
fn playing_now(items: &[RecentItem], song: &str, list: &str) -> Option<usize> {
    let last = |uri: &str| items.iter().position(|i| !uri.is_empty() && (i.uri == uri || is_liked(&i.uri) && is_liked(uri)));
    last(song).or_else(|| last(list))
}

impl Desk {
    pub fn page(&mut self, ui: &mut Ui, route: &Route, p: Option<&Page>) {
        let covers = matches!((route, p), (Route::Home(_), _) | (_, Some(Page::Library(_) | Page::Search(..) | Page::Recent(_) | Page::Browse(_) | Page::User(_) | Page::Cards(_))));
        let draw = |ui: &mut Ui| match (route, p) {
            (Route::Settings, _) => self.settings(ui),
            (Route::Home(id), _) => self.home(ui, route, id, p),
            (_, None) => self.pending(ui, route),
            (Route::Recents(from), Some(Page::Recent(r))) => self.recents(ui, *from, r),
            (_, Some(p)) => match p {
                Page::Library(_) => self.library_page(ui, route),
                Page::Search(s) => self.results(ui, s),
                Page::Browse(cards) => self.browse(ui, cards),
                Page::List(_) | Page::Album(_) | Page::Artist(_) | Page::Track(_) | Page::Show(..) => self.collection(ui, p),
                Page::Episode(e) => self.episode(ui, e),
                Page::User(u) => self.user(ui, route, u),
                Page::Cards(c) => self.cards_page(ui, c),
                Page::Files(ts) => self.files(ui, ts),
                _ => (),
            },
        };
        if *route == Route::Settings {
            return ui.with_max_width(TEXT, draw);
        }
        let most = if covers { f32::MAX } else if matches!(p, Some(Page::Episode(_))) { TEXT } else { PAGE };
        // Narrower pages keep the left edge of the others, so titles do not jump.
        let w = ui.available_width().min(most);
        ui.vertical(w, draw)
    }
    fn search_filters(&self, ui: &mut Ui) -> usize {
        let mut selected = self.v.search_filter;
        let full = ui.available_width();
        let gap = 8.;
        let mut lines: Vec<Vec<(usize, f32)>> = Vec::new();
        let mut line = Vec::new();
        let mut used = 0.;
        for (i, label) in SEARCH_FILTERS.iter().enumerate() {
            let w = ui.ctx.measure(tr(label), 13.5, Weight::Semibold).x + 26.;
            if !line.is_empty() && used + w > full {
                lines.push(std::mem::take(&mut line));
                used = 0.;
            }
            used += w + gap;
            line.push((i, w));
        }
        if !line.is_empty() {
            lines.push(line);
        }
        for line in lines {
            let r = row(ui, 34.);
            let mut x = r.left();
            for (i, w) in line {
                let b = rect(x, r.top() + 1., w, 32.);
                if pill(
                    ui,
                    ("search-filter", i),
                    b,
                    tr(SEARCH_FILTERS[i]),
                    None,
                    self.v.search_filter == i,
                ) {
                    selected = i;
                }
                x += w + gap;
            }
        }
        selected
    }
    /// The page of `route` in its scroll area. Search keeps its filters above
    /// the area, and every filter scrolls on its own. Returns how far the
    /// page is scrolled.
    pub fn page_view(
        &mut self,
        ui: &mut Ui,
        route: &Route,
        p: Option<&Page>,
        area: Rect,
        insets: (f32, f32),
        fade: (f32, f32),
    ) -> f32 {
        let search = matches!(route, Route::Search(q) if !q.is_empty());
        let filter = if search { self.v.search_filter } else { 0 };
        let key = (route.clone(), filter);
        let mut selected = filter;
        let mut position = 0.;
        ui.in_rect(&key, area, |ui| {
            let mut top_inset = insets.0;
            let mut view_top = area.top() + insets.0;
            if search {
                ui.spacing = 0.;
                ui.space(insets.0);
                selected = self.search_filters(ui);
                ui.space(6.);
                top_inset = 4.;
                view_top = ui.next_pos().y;
                if let Some(place) = self.v.search_scroll.get_mut(&key).filter(|_| p.is_some()) {
                    if place.resized(area.width()) || scroll_offset(ui, "page").y == 0. {
                        restore_scroll_offset(ui, "page", vec2(0., place.y));
                    }
                }
                self.v.search_list = None;
            }
            ScrollArea::new()
                .id("page")
                .height(ui.available_height())
                .fade(fade.0, fade.1)
                .insets(top_inset, insets.1)
                .show(ui, |ui| {
                    ui.spacing = 10.;
                    self.page(ui, route, p)
                });
            position = scroll_position(ui, "page").y;
            if search && p.is_some() && !self.v.rendering_old {
                let y = scroll_offset(ui, "page").y;
                if y > 0.5 {
                    let list = self
                        .v
                        .search_list
                        .map(|(k, top)| (k, top - view_top + position));
                    let place = self.v.search_scroll.entry(key.clone()).or_default();
                    place.scrolled(y);
                    if place.laid_out(list, area.width()) {
                        restore_scroll_offset(ui, "page", vec2(0., place.y));
                        ui.ctx.request_repaint();
                    }
                } else {
                    self.v.search_scroll.remove(&key);
                }
            }
        });
        // The scroll area keeps its original filter's widget ID for this frame.
        if selected != filter && !self.v.rendering_old {
            self.v.search_filter = selected;
            ui.ctx.request_repaint();
        }
        position
    }
    /// What a route shows before its page is there: the reason it failed, or its outline.
    fn pending(&mut self, ui: &mut Ui, route: &Route) {
        if let Some(why) = self.errors.get(route).copied() {
            lower(ui);
            if state(ui, Icon::Wifi, tr("Couldn’t open this page"), why, Some((tr("Try again"), Icon::Repeat))) {
                self.reload(route.clone())
            }
        } else {
            lower(ui);
        }
    }

    // ----- collections -----

    fn collection(&mut self, ui: &mut Ui, p: &Page) {
        let mut liked_list = false;
        let mut order: Option<Vec<usize>> = None;
        let mut sort_setting: Option<PlaylistSortSetting> = None;
        if let Page::List(l) = p {
            liked_list = l.uri == LIKED || l.uri == LIKED_SONGS_URI || self.route.uri() == LIKED;
            let sort = self.playlist_sort_for(&l.uri, liked_list);
            sort_setting = Some(sort);
            order = Some(playlist_sort_order(&l.tracks, sort));
        }
        let Some(h) = Head::of(p) else { return };
        ui.spacing = 0.;
        self.head(ui, &h, order.as_deref());
        ui.space(12.);
        // A playlist has its description in the head there.
        if !h.text.is_empty() && !(css::spotify() && matches!(p, Page::List(_))) {
            self.blurb(ui, h.rows.uri, &h.text, 2);
            ui.space(12.);
        }
        let own = h.own;
        match p {
            Page::Show(s, tracks) => {
                if s.show.is_podcast {
                    self.episode_sort_control(ui, &s.show.uri);
                    if !css::spotify() {
                        ui.space(8.)
                    }
                }
                self.episodes(ui, s, tracks)
            }
            Page::Artist(a) => {
                if !h.rows.tracks.is_empty() {
                    section_title(ui, tr("Popular"));
                    self.some_rows(ui, h.rows, 5)
                }
                self.shelf_strip(ui, "Albums", &a.albums);
                self.shelf_strip(ui, "Singles & EPs", &a.singles);
                let bio = strip_html(&a.bio);
                if !bio.is_empty() {
                    ui.space(24.);
                    section_title(ui, tr("About"));
                    ui.space(4.);
                    self.blurb(ui, "bio", &bio, 5)
                }
            }
            _ if h.rows.tracks.is_empty() => {
                let action = own.then_some((tr("Find songs"), Icon::Search));
                if state(ui, Icon::Music, tr("No songs here yet"), if own { tr("Search for one and add it from its menu") } else { tr("Check back later") }, action) {
                    self.v.focus_search = true;
                    self.go(Route::Search(String::new()))
                }
            }
            Page::Track(t) => self.song(ui, t, h.rows),
            Page::List(l) => {
                let picked = self.playlist_sort_control(ui, &l.uri, liked_list);
                if Some(picked) != sort_setting {
                    order = Some(playlist_sort_order(&l.tracks, picked));
                }
                self.mix_tools(ui, l, own);
                if !css::spotify() {
                    ui.space(8.)
                }
                let art = h.rows.art && ui.available_width() >= TIGHT;
                self.rows(ui, Rows { art, order: order.as_deref(), ..h.rows });
            }
            _ => {
                let art = h.rows.art && ui.available_width() >= TIGHT;
                self.rows(ui, Rows { art, order: None, ..h.rows });
                if let Page::Album(a) = p {
                    ui.space(16.);
                    para(ui, &a.copyright)
                }
            }
        }
    }
    fn playlist_sort_control(&mut self, ui: &mut Ui, uri: &str, liked: bool) -> PlaylistSortSetting {
        let current = self.playlist_sort_for(uri, liked);
        let choices: &[PlaylistSort] = if liked { &LIKED_SORTS } else { &PLAYLIST_SORTS };
        let labels: Vec<&str> = choices.iter().map(|k| playlist_sort_label(*k, liked)).collect();
        let mut idx = choices.iter().position(|k| *k == current.key).unwrap_or(0);
        let flat = css::spotify();
        // There it stands at the end of the line of buttons above.
        let a = if flat { self.v.head_actions } else { row(ui, 38.) };
        self.v.head_actions = a;
        let combo_w = if flat { 176. } else { (a.width() * 0.4).clamp(150., 240.) };
        let combo = if flat { sub(a, a.width() - combo_w - 38., 11., combo_w, 34.) } else { sub(a, 0., 2., combo_w, 34.) };
        if flat && self.mixes(uri) {
            let r = ui.interact(ui.make_id(("mixed-sort", uri)), combo, Sense::Hover);
            text(ui, sub(combo, 12., 0., combo.width() - 36., combo.height()), tr("Custom order"), 14., Weight::Medium, MUTED);
            ui.painter().icon(vec2(combo.right() - 12., combo.center().y), 16., Icon::Sliders, MUTED);
            if r.hovered {
                ui.ctx.cursor = rust_glass::context::Cursor::NotAllowed;
                tooltip(ui.ctx, r.id, combo, tr("Turn off mix to change your sort order"));
            }
            return current;
        }
        let picked = ui.in_rect(("playlist-sort", uri), combo, |ui| {
            ComboBox::new(&mut idx, &labels)
                .width(combo.width())
                .show(ui)
        });
        let mut next = current;
        if picked {
            if let Some(key) = choices.get(idx).copied() {
                next = PlaylistSortSetting::new(key);
            }
        }
        if next.key != PlaylistSort::Custom {
            let dir = sub(combo, combo_w + 6., 1., 32., 32.);
            let label = if next.desc { tr("Descending") } else { tr("Ascending") };
            if icon(
                ui,
                ("playlist-sort-dir", uri),
                dir,
                if next.desc { Icon::ArrowDown } else { Icon::ArrowUp },
                label,
                false,
            ) {
                next.desc = !next.desc;
            }
        }
        if next != current {
            self.extra.playlist_sort.insert(uri.to_string(), next);
            self.save();
        }
        next
    }
    /// Oldest or newest episode first, in the same place as a playlist's order.
    fn episode_sort_control(&mut self, ui: &mut Ui, uri: &str) {
        let current = self.episode_sort_for(uri);
        let choices = EpisodeSort::ALL;
        let labels: Vec<&str> = choices.iter().map(|k| k.label()).collect();
        let mut idx = choices.iter().position(|k| *k == current).unwrap_or(0);
        let flat = css::spotify();
        let a = if flat { self.v.head_actions } else { row(ui, 38.) };
        self.v.head_actions = a;
        let w = if flat { 176. } else { (a.width() * 0.4).clamp(150., 240.) };
        let combo = if flat { sub(a, a.width() - w, 11., w, 34.) } else { sub(a, 0., 2., w, 34.) };
        let picked = ui.in_rect(("episode-sort", uri), combo, |ui| {
            ComboBox::new(&mut idx, &labels)
                .width(combo.width())
                .show(ui)
        });
        if picked {
            if let Some(&next) = choices.get(idx) {
                if next != current {
                    self.set_episode_sort(uri, next);
                }
            }
        }
    }
    /// One song makes a short page, so it is shown among the rest of its album.
    fn song(&mut self, ui: &mut Ui, t: &Track, alone: Rows) {
        let album = t.album.as_ref().filter(|a| a.uri.starts_with("spotify:album:")).map(|a| Route::item(&a.uri));
        if let Some(r) = &album {
            self.ensure(r)
        }
        match album.as_ref().and_then(|r| self.pages.get(r).cloned()).as_deref() {
            Some(Page::Album(a)) if a.tracks.len() > 1 => {
                section_title(ui, &tf("From {title}", &[("title", &a.title)]));
                self.rows(ui, Rows { name: &a.title, uri: &a.uri, tracks: &a.tracks, order: None, own: None, limit: usize::MAX, art: false })
            }
            _ => {
                // Wait for the album page instead of briefly flashing the
                // single-track fallback (with cover) before the album rows.
                if album
                    .as_ref()
                    .is_some_and(|r| !self.pages.contains_key(r) && !self.errors.contains_key(r))
                {
                    return;
                }
                self.rows(ui, alone)
            }
        }
    }
    /// Where the cover of a page head is while the page is not scrolled.
    pub fn hero_slot(body: Rect, inset: f32) -> Rect {
        let w = body.width().min(PAGE);
        let z = if css::spotify() { spotify::head_cover(w) } else if w < TIGHT { TIGHT_HEAD } else { HEAD };
        rect(body.left(), body.top() + inset, z, z)
    }
    /// The cover of a page head, unless it is still on its way from the card that opened the page.
    pub fn hero_cover(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet, round: bool, fallback: Icon) {
        if !self.v.rendering_old {
            self.v.hero_current = Some((self.route.clone(), a));
            if let Some(b) = self.v.morph_back.as_mut().filter(|b| b.dest == self.route && b.hero.is_none()) {
                b.hero = Some(a)
            }
        }
        if !self.morph_hides_hero(ui.ctx.time) {
            self.cover(ui, a, art, round, fallback)
        }
    }
    /// Cover, name, facts and actions within the height of the cover.
    fn head(&mut self, ui: &mut Ui, h: &Head, order: Option<&[usize]>) {
        if css::spotify() {
            return self.spotify_head(ui, h, order);
        }
        let tight = ui.available_width() < TIGHT;
        let (z, gap, size, line) = if tight { (TIGHT_HEAD, 16., 22., 28.) } else { (HEAD, 24., 30., 40.) };
        let a = row(ui, z);
        self.hero_cover(ui, sub(a, 0., 0., z, z), h.art, h.round, if h.liked { Icon::Heart } else { Icon::Music });
        let b = Rect { min: vec2(a.left() + z + gap, a.top()), max: a.max };
        let w = b.width();
        self.head_title(ui, sub(b, 0., 0., w, line), h.title, size, h.verified);
        let mut y = line;
        if !h.artists.is_empty() {
            let t = Track { artists: h.artists.to_vec(), ..Default::default() };
            self.artist_line(ui, ui.make_id("by"), sub(b, 0., y, w, 20.), &t, 14.);
            y += 20.;
        }
        let mut x = 0.;
        if !h.owner.is_empty() {
            x = ui.ctx.measure(h.owner, 14., Weight::Regular).x;
            if link_text_ex(ui, "owner", sub(b, 0., y, w, 20.), h.owner, 14., Weight::Regular, MUTED).0 {
                self.go(Route::User(format!("spotify:user:{}", h.owner_id)))
            }
        }
        let more = if x > 0. && !h.facts.is_empty() { ", " } else { "" };
        text(ui, sub(b, x, y, w - x, 20.), &format!("{more}{}", h.facts.join(", ")), 14., Weight::Regular, MUTED);
        self.actions(ui, sub(b, 0., z - 44., w, 44.), h, order)
    }
    /// The head of a page without songs: a cover and a name, in one of two `sizes`. Returns what is
    /// next to the cover, its height, and where the lines under the name begin.
    fn small_head(&mut self, ui: &mut Ui, cover: (&ImageSet, bool, Icon), kind: &str, title: &str, sizes: (f32, f32)) -> (Rect, f32, f32) {
        if css::spotify() {
            let below = 92.;
            return (self.poster(ui, cover, kind, title, false, below), below, 0.);
        }
        let tight = ui.available_width() < TIGHT;
        let (z, gap, size, line) = if tight { (TIGHT_HEAD, 16., sizes.1, 28.) } else { (HEAD, 24., sizes.0, 40.) };
        let a = row(ui, z);
        self.hero_cover(ui, sub(a, 0., 0., z, z), cover.0, cover.1, cover.2);
        let b = Rect { min: vec2(a.left() + z + gap, a.top()), max: a.max };
        self.head_title(ui, sub(b, 0., 0., b.width(), line), title, size, false);
        (b, z, line)
    }
    fn head_title(&mut self, ui: &mut Ui, a: Rect, title: &str, size: f32, verified: bool) {
        let name = sub(a, 0., 0., a.width() - if verified { 32. } else { 0. }, a.height());
        text(ui, name, title, size, Weight::Bold, WHITE);
        let full = ui.ctx.measure(title, size, Weight::Bold).x;
        if verified {
            verified_badge(ui, vec2(a.left() + full.min(name.width()) + 18., a.center().y + 1.), size * 0.74)
        }
        if full > name.width() {
            let r = ui.interact(ui.make_id("name"), name, Sense::Hover);
            if r.hovered {
                tooltip(ui.ctx, r.id, name, title)
            }
        }
    }
    /// Play, shuffle, save and more, left-aligned in `a`. Its height is that of the play button.
    pub fn actions(&mut self, ui: &mut Ui, a: Rect, h: &Head, order: Option<&[usize]>) {
        let (name, uri, raw) = (h.rows.name, h.rows.uri, h.rows.tracks);
        let ordered: Vec<Track>;
        let ts: &[Track] = if let Some(o) = order {
            ordered = o.iter().filter_map(|&i| raw.get(i).cloned()).collect();
            &ordered
        } else {
            raw
        };
        let on = self.audio.is_context_active(uri);
        let (flat, z) = (css::spotify(), a.height());
        let mid = |x: f32, w: f32, h: f32| sub(a, x, (z - h) * 0.5, w, h);
        // Buttons without words, and the step from one to the next.
        let (side, step) = if flat { (48., 52.) } else { (40., 44.) };
        let mut x = 0.;
        if !ts.is_empty() {
            let pressed = if flat && self.mixes(uri) {
                mixer::mix_play(ui, mid(0., z, z), on && self.audio.is_playing(), on && self.audio.audio_loading)
            } else {
                play(ui, "context", mid(0., z, z), on && self.audio.is_playing(), on && self.audio.audio_loading)
            };
            if pressed {
                if on { self.toggle() } else { self.start(name, uri, ts, 0) }
            }
            x = z + if flat { 20. } else { 14. };
            // Episodes have an order, and one song has nothing to shuffle.
            if ts.len() > 1 && !uri.starts_with("spotify:show:") {
                if icon(ui, "random", mid(x - 4., side, side), Icon::Shuffle, tr("Shuffle"), on && self.audio.shuffle) {
                    if on {
                        self.toggle_shuffle_active()
                    } else if flat && self.mixes(uri) {
                        self.request_mix_action(mixer::MixAction::ShuffleList(name.into(), uri.into(), ts.to_vec(), ui.ctx.frame as usize % ts.len()), ui.ctx);
                    } else {
                        self.player.set_shuffle(true);
                        self.start(name, uri, ts, ui.ctx.frame as usize % ts.len())
                    }
                }
                x += if flat { step } else { 46. }
            }
        }
        if let Some(kind) = h.saves {
            let saved = self.saved(uri);
            let label = match (matches!(kind, LibraryKind::Artist | LibraryKind::Show), saved) {
                (true, true) => tr("Following"),
                (true, false) => tr("Follow"),
                (false, true) => tr("Saved"),
                (false, false) => tr("Save"),
            };
            let i = match (flat, saved) {
                (true, true) => Icon::CheckCircle,
                (true, false) => Icon::PlusCircle,
                (false, true) => Icon::Check,
                (false, false) => Icon::Plus,
            };
            // In the smallest window with a side panel the words would push the menu out of the page.
            let save_w = button_width(ui, label, 14., 51., 116.);
            let words = !flat && a.width() >= x + save_w + 48.;
            // People and podcasts are followed, which has a word there too.
            let follow = flat && matches!(kind, LibraryKind::Artist | LibraryKind::Show);
            let follow_w = ui.ctx.measure(label, 14., Weight::Bold).x + 32.;
            let pressed = if follow { outline(ui, "save", mid(x + 4., follow_w, 32.), label) } else if words { pill(ui, "save", mid(x, save_w, 36.), label, Some(i), false) } else { icon(ui, "save", mid(x, side, side), i, label, saved) };
            if pressed {
                let item = LibraryItem { name: name.into(), uri: uri.into(), kind, art: h.art.clone(), ..Default::default() };
                self.change(ui.ctx, Change::Save(item, !saved))
            }
            x += if follow { follow_w + 16. } else if words { save_w + 8. } else { step };
        }
        if let Some(uri) = h.download {
            let uri = canonical_uri(uri);
            let state = match self.download.as_ref().filter(|d| d.uri == uri) {
                Some(d) => DownloadButton::Active {
                    done: d.done,
                    total: d.total,
                    canceling: d.canceling,
                },
                None if self.is_downloaded(&uri) => DownloadButton::Done,
                None => DownloadButton::Idle,
            };
            let (label, symbol, on, kind) = match state {
                DownloadButton::Active { done, total, canceling } => {
                    let label = if canceling {
                        tr("Canceling…").to_string()
                    } else if total > 0 {
                        tf(
                            "Downloading {done} of {total}",
                            &[("done", &done.to_string()), ("total", &total.to_string())],
                        )
                    } else {
                        tr("Downloading…").to_string()
                    };
                    (label, if canceling { Icon::Check } else { Icon::Close }, canceling, 1u8)
                }
                DownloadButton::Done => (tr("Downloaded").to_string(), if flat { Icon::DownloadCircle } else { Icon::Check }, true, 2),
                DownloadButton::Idle => (tr("Download").to_string(), if flat { Icon::DownloadCircle } else { Icon::Download }, false, 0),
            };
            let pill_w = ui.ctx.measure(&label, 14., Weight::Semibold).x + 51.;
            let words = !flat && a.width() >= x + pill_w + 48.;
            let icon_only = !words && a.width() >= x + 44. + 40. + 4.;
            if words || icon_only {
                let w = if words { pill_w.max(96.) } else { side };
                let pressed = if flat {
                    download_button(ui, "download", mid(x, side, side), state)
                } else if words {
                    pill(ui, "download", mid(x, w, 36.), &label, Some(symbol), on)
                } else {
                    icon(ui, "download", mid(x, side, side), symbol, &label, on)
                };
                if pressed {
                    match kind {
                        1 => self.cancel_download(ui.ctx, &uri),
                        2 => self.remove_download(ui.ctx, &uri),
                        _ => self.start_download(ui.ctx, &uri),
                    }
                }
                x += if flat { step } else { w + 8. };
            }
        }
        if let Some(src) = h.export_album {
            let active = self
                .v
                .export
                .as_ref()
                .filter(|e| e.source == src)
                .map(|e| (e.done, e.total, e.canceling));
            let state = match active {
                Some((done, total, canceling)) => DownloadButton::Active {
                    done,
                    total,
                    canceling,
                },
                None => DownloadButton::Idle,
            };
            let (label, symbol, on, kind) = match active {
                Some((done, total, canceling)) => {
                    let label = if canceling {
                        tr("Canceling…").to_string()
                    } else if total > 0 {
                        tf(
                            "Downloading {done} of {total}",
                            &[("done", &done.to_string()), ("total", &total.to_string())],
                        )
                    } else {
                        tr("Downloading…").to_string()
                    };
                    (label, if canceling { Icon::Check } else { Icon::Close }, canceling, 1u8)
                }
                None => (
                    tr("Download").to_string(),
                    if flat { Icon::DownloadCircle } else { Icon::Download },
                    false,
                    0u8,
                ),
            };
            let pill_w = ui.ctx.measure(&label, 14., Weight::Semibold).x + 51.;
            let words = !flat && a.width() >= x + pill_w + 48.;
            let icon_only = !words && a.width() >= x + 44. + 40. + 4.;
            if words || icon_only {
                let w = if words { pill_w.max(96.) } else { side };
                let pressed = if flat {
                    download_button(ui, "export-album", mid(x, side, side), state)
                } else if words {
                    pill(ui, "export-album", mid(x, w, 36.), &label, Some(symbol), on)
                } else {
                    icon(ui, "export-album", mid(x, side, side), symbol, &label, on)
                };
                if pressed {
                    if kind == 1 {
                        self.cancel_export(ui.ctx);
                    } else {
                        self.start_export(ui.ctx, h.rows.tracks.to_vec(), src.into(), None);
                    }
                }
                x += if flat { step } else { w + 8. };
            }
        }
        if icon(ui, "more", mid(x, side, side), Icon::Ellipsis, tr("More options"), false) {
            self.popup(ui.ctx, Menu::Details(uri.into(), name.into(), h.own))
        }
    }
    /// Running text cut to a few lines, with a way to read the rest.
    fn blurb(&mut self, ui: &mut Ui, key: &str, s: &str, lines: usize) {
        let w = ui.available_width().min(680.);
        let open = self.v.opened.contains(key);
        let short = clamp(ui, s, 13.5, Weight::Regular, w, lines);
        let whole = ui.layout_text(s, &TextStyle::new(13.5).wrap(w));
        let l = if open { whole.clone() } else { short.clone() };
        let a = row(ui, l.size.y);
        ui.painter().text(a.min, &l, MUTED);
        if whole.size.y > short.size.y + 1. {
            let a = row(ui, 24.);
            if link_text_ex(ui, ("read", key), a, if open { tr("Show less") } else { tr("Show more") }, 13., Weight::Semibold, WHITE).0 && !self.v.opened.remove(key) {
                self.v.opened.insert(key.into());
            }
        }
    }
    /// The first rows, and the rest in place when asked for.
    fn some_rows(&mut self, ui: &mut Ui, list: Rows, few: usize) {
        let (all, key) = (list.tracks.len(), format!("{:?}", self.route));
        let open = self.v.opened.contains(&key);
        let art = ui.available_width() >= TIGHT;
        self.rows(ui, Rows { limit: if open { usize::MAX } else { few }, art, ..list });
        if all > few {
            ui.space(8.);
            let label = if open {
                tr("Show fewer").to_string()
            } else {
                tf("Show all {count} songs", &[("count", &all.to_string())])
            };
            let w = ui.ctx.measure(&label, 13., Weight::Semibold).x + 28.;
            let a = row(ui, 32.);
            if chip(ui, ("all", &key), sub(a, 0., 0., w, 32.), &label, 13., false) && !self.v.opened.remove(&key) {
                self.v.opened.insert(key);
            }
        }
    }
    fn episodes(&mut self, ui: &mut Ui, s: &ShowPage, tracks: &[Track]) {
        section_title(ui, if s.show.is_audiobook { tr("Chapters") } else { tr("Episodes") });
        ui.space(4.);
        if s.episodes.is_empty() {
            state(ui, Icon::Mic, tr("Nothing here yet"), tr("New episodes show up on this page"), None);
        }
        for (i, (e, t)) in s.episodes.iter().zip(tracks).enumerate() {
            let b = sub(row(ui, 68.), 0., 0., ui.available_width(), 66.);
            if !ui.clip.intersects(&b) {
                continue;
            }
            self.v.right_targets.push((b, Menu::track(t.clone(), None)));
            let (r, _) = hit(ui, ("episode", &e.uri), b, &e.name);
            let on = self.current(&e.uri);
            let h = ui.ctx.animate_bool(r.id.with("inside"), r.hovered || self.over(ui, b), Tuning::SNAP);
            ui.painter().fill(b, 14., Color::white(0.075 * h).lerp(accent_color().fade(0.13), on as u8 as f32));
            self.cover(ui, sub(b, 8., 7., 52., 52.), &e.art, false, Icon::Mic);
            let w = b.width() - 76. - 64.;
            text(ui, sub(b, 76., 12., w, 22.), &e.name, 15., Weight::Semibold, if on { accent_color() } else { WHITE });
            text(ui, sub(b, 76., 35., w, 20.), &self.episode_facts(e), 13., Weight::Regular, MUTED);
            let old = ui.opacity;
            if !on {
                ui.opacity *= h
            }
            let pressed = play(ui, ("play", i), sub(b, b.width() - 52., 14., 38., 38.), self.playing(&e.uri), on && self.audio.audio_loading);
            ui.opacity = old;
            if pressed {
                self.play_index(&s.show.name, &s.show.uri, tracks, i, ui.ctx.time)
            } else if r.clicked() {
                self.open(ui.ctx, &e.uri)
            } else if r.secondary_clicked {
                self.popup(ui.ctx, Menu::track(t.clone(), None))
            }
        }
        self.episode_paging(ui, s, 40)
    }
    /// Podcasts start with the oldest episode. Their route offset counts from
    /// there, so "newer" is the way forward and "older" is the way back.
    fn episode_paging(&mut self, ui: &mut Ui, s: &ShowPage, size: u64) {
        if !s.show.is_podcast || self.episode_sort_for(&s.show.uri) == EpisodeSort::Newest {
            return self.paging(ui, s.next_offset, size);
        }
        let Route::Item(uri, at) = self.route.clone() else {
            return;
        };
        let older = (at > 0).then(|| at.saturating_sub(size));
        let newer = s.next_offset.filter(|n| *n > at);
        if older.is_none() && newer.is_none() {
            return;
        }
        ui.space(24.);
        let a = row(ui, 32.);
        let mut x = 0.;
        if let Some(n) = older {
            if chip(ui, "older", sub(a, x, 0., 88., 32.), tr("Older"), 13., false) {
                self.go(Route::Item(uri.clone(), n));
            }
            x += 96.;
        }
        if let Some(n) = newer {
            if chip(ui, "newer", sub(a, x, 0., 88., 32.), tr("Newer"), 13., false) {
                self.go(Route::Item(uri, n));
            }
        }
    }
    fn episode_facts(&self, e: &podcast::Episode) -> String {
        let video = if e.is_video { tr("plays as audio") } else { "" };
        [day(&e.release_date, true), format_duration_long(e.duration_ms), video.into()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
    }
    fn episode(&mut self, ui: &mut Ui, e: &podcast::Episode) {
        ui.spacing = 0.;
        let title = if e.name.is_empty() { tr("Untitled") } else { &e.name };
        let (b, z, line) = self.small_head(ui, (&e.art, false, Icon::Mic), tr("Episode"), title, (26., 20.));
        let w = b.width();
        let quiet = if css::spotify() { WHITE } else { MUTED };
        if link_text_ex(ui, "show", sub(b, 0., line, w, 20.), &e.show_name, 14., Weight::Regular, quiet).0 {
            self.open(ui.ctx, &e.show_uri)
        }
        text(ui, sub(b, 0., line + 20., w, 20.), &self.episode_facts(e), 14., Weight::Regular, quiet);
        let t = e.as_track();
        let c = sub(b, 0., z - 44., w, 44.);
        let on = self.current(&e.uri);
        if play(ui, "play", sub(c, 0., 0., 44., 44.), self.playing(&e.uri), on && self.audio.audio_loading) {
            if on { self.toggle() } else { self.single(&t) }
        }
        let queue = button_width(ui, tr("Add to queue"), 14., 51., 134.).min(c.width() - 142.);
        if pill(ui, "queue", sub(c, 58., 4., queue, 36.), tr("Add to queue"), Some(Icon::Queue), false) {
            self.queue_track_active(&t, false);
            ui.ctx.toast(Some(Icon::Check), tr("Added to queue"))
        }
        self.heart(ui, "like", sub(c, queue + 64., 4., 36., 36.), &t, 1.);
        if icon(ui, "more", sub(c, queue + 102., 2., 40., 40.), Icon::Ellipsis, tr("More options"), false) {
            self.popup(ui.ctx, Menu::track(t, None))
        }
        ui.space(20.);
        if !e.playable {
            para(ui, tr("This title may need a separate purchase or subscription."));
            ui.space(12.);
        }
        para(ui, &strip_html(&e.description))
    }
    /// Newer and older pages of a list that comes in pieces of `size`.
    fn paging(&mut self, ui: &mut Ui, next: Option<u64>, size: u64) {
        let (at, route): (u64, Box<dyn Fn(u64) -> Route>) = match self.route.clone() {
            Route::Item(u, n) => (n, Box::new(move |i| Route::Item(u.clone(), i))),
            Route::Recents(n) => (n, Box::new(Route::Recents)),
            _ => return,
        };
        let older = next.filter(|n| *n > at);
        if at == 0 && older.is_none() {
            return;
        }
        ui.space(24.);
        let a = row(ui, 32.);
        let newer = button_width(ui, tr("Newer"), 13., 28., 88.);
        if at > 0 && chip(ui, "newer", sub(a, 0., 0., newer, 32.), tr("Newer"), 13., false) {
            self.go(route(at.saturating_sub(size)))
        }
        if let Some(n) = older {
            let older = button_width(ui, tr("Older"), 13., 28., 88.);
            if chip(ui, "older", sub(a, if at > 0 { newer + 8. } else { 0. }, 0., older, 32.), tr("Older"), 13., false) {
                self.go(route(n))
            }
        }
    }

    // ----- home, recents, people -----

    fn home(&mut self, ui: &mut Ui, route: &Route, id: &str, p: Option<&Page>) {
        let h = match p {
            Some(Page::Home(h)) => Some(h),
            _ => None,
        };
        if let Some(h) = h.filter(|h| !h.chips.is_empty()) {
            self.v.chips = h.chips.clone();
        }
        ui.spacing = 0.;
        let mut chips: Vec<_> = self.v.chips.iter().map(|c| (c.id.clone(), tr(&c.label).to_string())).collect();
        if !chips.iter().any(|c| c.0.is_empty()) {
            chips.insert(0, (String::new(), tr("All").into()))
        }
        let labels: Vec<_> = chips.iter().map(|c| c.1.as_str()).collect();
        let active = chips.iter().position(|c| c.0 == id).unwrap_or(0);
        if let Some(n) = self.choices(ui, "facets", &labels, active) {
            let target = Route::Home(chips[n].0.clone());
            if let Some(h) = h {
                self.v.home_prev = Some(h.clone());
                self.v.home_dir = if n >= active { 1. } else { -1. };
                self.v.home_at = ui.ctx.time;
            }
            // Only the cards below slide: the facet buttons stay still.
            self.v.next_transition = Some(Transition::None);
            self.go(target);
            return;
        }
        ui.space(16.);
        let Some(h) = h else { return self.pending(ui, route) };
        if h.sections.is_empty() {
            self.v.home_prev = None;
            state(ui, Icon::Music, tr("Nothing in this category yet"), tr("Choose another one above"), None);
            return;
        }
        let w = ui.available_width();
        let top = ui.next_pos().y;
        let reduce = self.extra.reduce || ui.ctx.theme.reduce_motion;
        let switching = self.v.home_prev.is_some();
        let dir = if self.v.home_dir == 0. { 1. } else { self.v.home_dir };
        let x = if switching && !reduce {
            ((ui.ctx.time - self.v.home_at) / 0.24).clamp(0., 1.) as f32
        } else {
            1.
        };
        if x < 1. {
            ui.ctx.request_repaint();
        }
        let ease_out = |v: f32| {
            let v = v.clamp(0., 1.);
            1. - (1. - v).powi(3)
        };
        // The same timing as page switches: the old body leaves first and the
        // new one slides in from the side the chosen button points at.
        let out = ease_out(x / 0.26);
        let inn = ease_out((x - 0.20) / 0.80);
        let old_dx = if switching && !reduce { -dir * 8. * out } else { 0. };
        let new_dx = if switching && !reduce { dir * 16. * (1. - inn) } else { 0. };
        let old_alpha = if switching && !reduce { 1. - out } else { 0. };
        let new_alpha = if switching && !reduce { inn } else { 1. };
        let entered = self.v.entered;
        if switching {
            self.v.entered = f64::NEG_INFINITY;
        }
        let mut old_h = 0.;
        if old_alpha > 0.001 {
            if let Some(prev) = self.v.home_prev.clone() {
                old_h = self.home_layer(ui, &prev, vec2(old_dx, 0.), old_alpha, top, w, 0);
            }
        }
        let new_h = self.home_layer(ui, h, vec2(new_dx, 0.), new_alpha, top, w, 1);
        self.v.entered = entered;
        ui.allocate(vec2(w, new_h.max(old_h)));
        if x >= 1. {
            self.v.home_prev = None;
        }
    }
    fn home_body(&mut self, ui: &mut Ui, h: &HomeData) {
        let Some(first) = h.sections.first() else {
            return;
        };
        let cols = columns(ui);
        let n = first.cards.len();
        let n = if n > cols { n - n % cols } else { n };
        let cells_h = if css::spotify() { 58. } else { ENTRY };
        for (i, b) in cells(ui, n, cols, vec2(12., 8.), cells_h) {
            let c = &first.cards[i];
            self.entry(ui, i, b, c, self.audio.is_context_active(&c.uri))
        }
        for s in &h.sections[1..] {
            self.shelf_strip(ui, &s.title, &s.cards);
        }
    }
    /// A Home facet's cards below the fixed line of buttons, moved and faded while switching.
    fn home_layer(
        &mut self,
        ui: &mut Ui,
        h: &HomeData,
        off: Vec2,
        alpha: f32,
        top: f32,
        w: f32,
        tag: u8,
    ) -> f32 {
        let (layer, id, clip, mask, opacity, surface) =
            (ui.layer, ui.id, ui.clip, ui.mask, ui.opacity, ui.surface);
        let mut dui = Ui::new(
            ui.ctx,
            layer,
            id.with(("home-layer", tag)),
            rect(ui.max_rect.min.x + off.x, top + off.y, w, 6000.),
        );
        dui.clip = clip;
        dui.mask = mask;
        dui.opacity = opacity * alpha;
        dui.surface = surface;
        dui.spacing = 0.;
        dui.enabled = tag == 1;
        self.home_body(&mut dui, h);
        dui.used().height()
    }
    /// A line of choices, one of them taken. Returns another one when it is pressed.
    fn choices(&mut self, ui: &mut Ui, key: &'static str, labels: &[&str], on: usize) -> Option<usize> {
        let widths: Vec<f32> = labels.iter().map(|l| ui.ctx.measure(l, 13.5, Weight::Semibold).x + 28.).collect();
        let at = flow(&widths, 8., ui.available_width());
        let a = row(ui, 32. + 40. * at.last().map_or(0, |p| p.1) as f32);
        let mut picked = None;
        for (n, label) in labels.iter().enumerate() {
            let b = sub(a, at[n].0, at[n].1 as f32 * 40., widths[n], 32.);
            if chip(ui, (key, label), b, label, 13.5, n == on) && n != on {
                picked = Some(n)
            }
        }
        picked
    }
    /// What was played, day by day.
    fn recents(&mut self, ui: &mut Ui, from: u64, r: &RecentsPage) {
        ui.spacing = 0.;
        page_title(ui, tr("Recents"));
        if r.items.is_empty() && from == 0 {
            state(ui, Icon::Clock, tr("Nothing played yet"), tr("What you play shows up here"), None);
            return;
        }
        let cols = columns(ui);
        let song = self.audio.now_playing.as_ref().map_or("", |t| &t.uri);
        let now = playing_now(&r.items, song, &self.audio.context_uri);
        let mut before = 0;
        for group in r.items.chunk_by(|a, b| day(&a.added_at, false) == day(&b.added_at, false)) {
            let title = day(&group[0].added_at, false);
            ui.space(20.);
            section_title(ui, if title.is_empty() { tr("Earlier") } else { &title });
            ui.space(8.);
            let cells_h = if css::spotify() { 58. } else { ENTRY };
            for (n, b) in cells(ui, group.len(), cols, vec2(12., 8.), cells_h) {
                let i = &group[n];
                let round = i.kind == EntityKind::Artist;
                let c = Card { uri: i.uri.clone(), kind: i.kind, title: i.title.clone(), subtitle: i.subtitle.clone(), art: i.art.clone(), color: i.color, round, track: None };
                self.entry(ui, before + n, b, &c, now == Some(before + n))
            }
            before += group.len();
        }
        self.paging(ui, r.next_offset, 50)
    }
    fn user(&mut self, ui: &mut Ui, route: &Route, p: &UserProfileView) {
        if css::spotify() {
            return self.spotify_user(ui, route, p);
        }
        ui.spacing = 0.;
        let name = [&p.display_name, &p.username].into_iter().find(|n| !n.is_empty()).map_or(tr("Listener"), String::as_str);
        let (b, z, line) = self.small_head(ui, (&p.image, true, Icon::User), tr("Profile"), name, (30., 22.));
        let w = b.width();
        let lists = p.total_public_playlists.max(p.public_playlists.len() as u64);
        let facts = tf(
            "{followers} followers, {following} following, {playlists} public playlists",
            &[
                ("followers", &format_count(p.followers)),
                ("following", &format_count(p.following)),
                ("playlists", &format_count(lists)),
            ],
        );
        text(ui, sub(b, 0., line, w, 20.), &facts, 14., Weight::Regular, MUTED);
        let about = [&p.pronouns, &p.location].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ");
        text(ui, sub(b, 0., line + 20., w, 20.), &about, 14., Weight::Regular, MUTED);
        let uname = if !p.username.is_empty() {
            p.username.clone()
        } else {
            route.uri().strip_prefix("spotify:user:").unwrap_or(route.uri()).to_string()
        };
        if !p.is_current_user {
            let on = p.is_following;
            if pill(ui, "follow", sub(b, 0., z - 40., 126., 36.), if on { tr("Following") } else { tr("Follow") }, Some(if on { Icon::Check } else { Icon::Plus }), false) {
                let uri = match route {
                    Route::User(u) if p.uri.is_empty() => u.clone(),
                    _ => p.uri.clone(),
                };
                self.change(ui.ctx, Change::Follow(uri, !on))
            }
        }
        let _ = uname;
        let bio = strip_html(&p.bio);
        if !bio.is_empty() {
            ui.space(12.);
            self.blurb(ui, "bio", &bio, 3)
        }
        if !p.top_artists.is_empty() {
            self.shelf_strip_with(
                ui,
                tr("Top artists this month"),
                Some(tr("Only visible to you")),
                &p.top_artists,
            );
        }
        for (label, cards) in [("Public Playlists", &p.public_playlists), ("Recently played artists", &p.recent_artists), ("Followers", &p.followers_list), ("Following", &p.following_list)] {
            if !cards.is_empty() {
                self.shelf_strip_with(ui, tr(label), None, cards);
            }
        }
        if [&p.top_artists, &p.public_playlists, &p.recent_artists, &p.followers_list, &p.following_list].iter().all(|l| l.is_empty()) {
            state(ui, Icon::User, tr("Nothing shared"), tr("This listener has no public playlists"), None);
        }
    }

    fn spotify_user(&mut self, ui: &mut Ui, route: &Route, p: &UserProfileView) {
        ui.spacing = 0.;
        ui.space(6.);
        let name = [&p.display_name, &p.username].into_iter().find(|n| !n.is_empty()).map_or(tr("Listener"), String::as_str);
        // Name bottom sits a little above the avatar bottom, the facts line over its lower edge.
        let b = self.poster(ui, (&p.image, true, Icon::User), tr("Profile"), name, false, 30.);
        let (w, bottom) = (b.width(), b.bottom());
        let lists = p.total_public_playlists.max(p.public_playlists.len() as u64);
        let uname = if !p.username.is_empty() {
            p.username.clone()
        } else {
            route.uri().strip_prefix("spotify:user:").unwrap_or(route.uri()).to_string()
        };
        enum StatLink {
            Followers,
            Following,
        }
        let mut segs: Vec<(String, Option<StatLink>)> = Vec::new();
        if lists > 0 {
            segs.push((tf("{count} Public Playlists", &[("count", &format_count(lists))]), None));
        }
        if p.followers > 0 {
            let link = (!p.followers_list.is_empty()).then_some(StatLink::Followers);
            segs.push((tf("{count} Followers", &[("count", &format_count(p.followers))]), link));
        }
        if p.following > 0 {
            let link = (!p.following_list.is_empty()).then_some(StatLink::Following);
            segs.push((tf("{count} Following", &[("count", &format_count(p.following))]), link));
        }
        let sy = bottom - 20.;
        let mut x = b.left();
        let mut open_people: Option<(String, Vec<Card>)> = None;
        for (i, (label, link)) in segs.iter().enumerate() {
            let tw = ui.ctx.measure(label, 12.5, Weight::Regular).x.min((b.right() - x).max(0.));
            let a = rect(x, sy, tw, 20.);
            if let Some(kind) = link {
                let (r, h) = hit(ui, ("profile-stat", i), a, label);
                text(ui, a, label, 12.5, Weight::Regular, WHITE);
                if h > 0.01 {
                    let ly = a.center().y + 12.5 * 0.52 + 1.;
                    ui.painter().line(vec2(x, ly), vec2(x + tw, ly), 1.2, WHITE.fade(h));
                }
                if r.clicked() {
                    open_people = Some(match kind {
                        StatLink::Followers => (tr("Followers").to_string(), p.followers_list.clone()),
                        StatLink::Following => (tr("Following").to_string(), p.following_list.clone()),
                    });
                }
            } else {
                text(ui, a, label, 12.5, Weight::Regular, MUTED);
            }
            x += tw;
            if i + 1 < segs.len() {
                let bw = ui.ctx.measure("•", 12.5, Weight::Regular).x;
                x += 6.;
                text(ui, rect(x, sy, bw, 20.), "•", 12.5, Weight::Regular, MUTED);
                x += bw + 6.;
            }
        }
        if let Some((title, cards)) = open_people {
            self.open_cards_page(ui.ctx, &title, None, &cards);
        }
        let about = [&p.pronouns, &p.location].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ");
        if !about.is_empty() {
            text(ui, rect(b.left(), sy - 20., w, 20.), &about, 12.5, Weight::Regular, MUTED);
        }
        // Below the header's sharp edge, the action row sits in the dark page area.
        ui.space(46.);
        let bar = row(ui, 44.);
        if p.is_current_user {
            if icon(
                ui,
                "profile-settings",
                sub(bar, 0., 1., 42., 42.),
                Icon::Gear,
                tr("Settings"),
                false,
            ) {
                self.go(Route::Settings)
            }
            if icon(
                ui,
                "profile-more",
                sub(bar, 46., 1., 42., 42.),
                Icon::Ellipsis,
                tr("More options"),
                false,
            ) {
                self.popup(ui.ctx, Menu::Profile { username: uname.clone(), own: true })
            }
        } else {
            let on = p.is_following;
            if pill(
                ui,
                "follow",
                sub(bar, 0., 4., 126., 36.),
                if on { tr("Following") } else { tr("Follow") },
                Some(if on { Icon::Check } else { Icon::Plus }),
                false,
            ) {
                let uri = match route {
                    Route::User(u) if p.uri.is_empty() => u.clone(),
                    _ => p.uri.clone(),
                };
                self.change(ui.ctx, Change::Follow(uri, !on))
            }
            if icon(
                ui,
                "profile-more",
                sub(bar, 136., 1., 42., 42.),
                Icon::Ellipsis,
                tr("More options"),
                false,
            ) {
                self.popup(ui.ctx, Menu::Profile { username: uname, own: false })
            }
        }
        let bio = strip_html(&p.bio);
        if !bio.is_empty() {
            ui.space(12.);
            self.blurb(ui, "bio", &bio, 3)
        }
        if !p.top_artists.is_empty() {
            self.shelf_strip_with(
                ui,
                tr("Top artists this month"),
                Some(tr("Only visible to you")),
                &p.top_artists,
            );
        }
        for (label, cards) in [("Public Playlists", &p.public_playlists), ("Recently played artists", &p.recent_artists), ("Followers", &p.followers_list), ("Following", &p.following_list)] {
            if !cards.is_empty() {
                self.shelf_strip_with(ui, tr(label), None, cards);
            }
        }
        if [&p.top_artists, &p.public_playlists, &p.recent_artists, &p.followers_list, &p.following_list].iter().all(|l| l.is_empty()) {
            state(ui, Icon::User, tr("Nothing shared"), tr("This listener has no public playlists"), None);
        }
    }

    // ----- search -----

    fn browse(&mut self, ui: &mut Ui, cards: &[BrowseCard]) {
        ui.spacing = 0.;
        page_title(ui, tr("Browse"));
        ui.space(12.);
        let cols = (ui.available_width() / 236.).floor().max(2.) as usize;
        for (i, b) in cells(ui, cards.len(), cols, vec2(12., 12.), 96.) {
            let c = &cards[i];
            let title = i18n::label(&c.title);
            let (r, h) = hit(ui, (&c.uri, &c.title), b, title);
            let col = Color::hex(c.color);
            let flat = css::spotify();
            let to = if flat { col } else { col.lerp(INK, 0.6) };
            ui.painter().gradient(b, if flat { 8. } else { 18. }, col.lerp(WHITE, 0.10 * h), to, vec2(0.6, 1.));
            self.cover(ui, sub(b, b.width() - 80., 16., 64., 64.), &c.art, false, Icon::Music);
            text(ui, sub(b, 16., 12., b.width() - 108., 28.), title, 17., Weight::Bold, WHITE);
            if r.clicked() {
                self.go(Route::Search(c.title.clone()))
            }
        }
    }
    fn empty_filter(&mut self, ui: &mut Ui, filter: usize) {
        let label = tr(SEARCH_FILTERS[filter]);
        let title = tf("No results in {label}", &[("label", label)]);
        state(
            ui,
            Icon::Search,
            &title,
            tr("Try another filter or query."),
            None,
        );
    }
    fn tile_grid(&mut self, ui: &mut Ui, key: &'static str, cards: &[Card], label: Option<&str>) {
        if let Some(label) = label {
            section_title(ui, tr(label));
            ui.space(8.);
        }
        self.v.search_list = Some((ListKind::Cards, ui.next_pos().y));
        let w = ui.available_width();
        let gap = self.look.space;
        let cols = ((w + gap) / (self.look.card + gap)).round().max(2.) as usize;
        let z = (w + gap) / cols as f32 - gap;
        for (i, b) in cells(ui, cards.len(), cols, vec2(gap, gap + 2.), z + 46.) {
            self.tile(
                ui,
                (key, "tile", i),
                b,
                &cards[i],
                self.card_target(&cards[i]),
            )
        }
    }
    fn results(&mut self, ui: &mut Ui, s: &SearchData) {
        ui.spacing = 0.;
        let filter = self.v.search_filter.min(SEARCH_FILTERS.len() - 1);
        let route = self.route.clone();
        match filter {
            0 => {
                let kinds: Vec<(&'static str, &Vec<Card>)> = [
                    ("Podcasts & shows", &s.podcasts),
                    ("Episodes", &s.episodes),
                    ("Audiobooks", &s.audiobooks),
                    ("Artists", &s.artists),
                    ("Albums", &s.albums),
                    ("Playlists", &s.playlists),
                    ("Profiles", &s.profiles),
                    ("Authors", &s.authors),
                ]
                .into_iter()
                .filter(|k| !k.1.is_empty())
                .collect();
                if s.top.is_none() && s.tracks.is_empty() && kinds.is_empty() {
                    return self.no_results(ui);
                }
                let shown = if ui.available_width() >= 760. && s.top.is_some() {
                    4
                } else {
                    5
                };
                self.best_results(ui, s, &kinds);
                if s.tracks.len() > shown {
                    ui.space(24.);
                    section_title(ui, tr("All songs"));
                    ui.space(8.);
                    self.v.search_list = Some((ListKind::Tracks, ui.next_pos().y));
                    let art = ui.available_width() >= TIGHT;
                    self.rows(
                        ui,
                        Rows {
                            name: tr("Search"),
                            uri: "",
                            tracks: &s.tracks,
                            order: None,
                            own: None,
                            limit: usize::MAX,
                            art,
                        },
                    );
                    self.search_more(ui, &route, s, SearchGroup::Tracks);
                }
            }
            1 => {
                if s.tracks.is_empty() {
                    return self.empty_filter(ui, filter);
                }
                section_title(ui, tr("Tracks"));
                ui.space(8.);
                self.v.search_list = Some((ListKind::Tracks, ui.next_pos().y));
                let art = ui.available_width() >= TIGHT;
                self.rows(
                    ui,
                    Rows {
                        name: tr("Search"),
                        uri: "",
                        tracks: &s.tracks,
                        order: None,
                        own: None,
                        limit: usize::MAX,
                        art,
                    },
                );
                self.search_more(ui, &route, s, SearchGroup::Tracks);
            }
            6 => {
                if s.episodes.is_empty() {
                    if s.podcasts.is_empty() {
                        return self.empty_filter(ui, filter);
                    }
                    self.tile_grid(ui, "podcasts", &s.podcasts, Some("Podcasts & shows"));
                    self.search_more(ui, &route, s, SearchGroup::Podcasts);
                } else {
                    if !s.podcasts.is_empty() {
                        let near = self.shelf_strip(ui, "Podcasts & shows", &s.podcasts);
                        let group = SearchGroup::Podcasts;
                        if self.v.search_errors.contains_key(&(route.clone(), group)) {
                            self.search_more(ui, &route, s, group);
                        } else if near {
                            self.load_more(&route, s, group);
                        }
                    }
                    ui.space(20.);
                    self.tile_grid(ui, "episodes", &s.episodes, Some("Episodes"));
                    self.search_more(ui, &route, s, SearchGroup::Episodes);
                }
            }
            _ => {
                let (label, key, cards, group) = match filter {
                    2 => ("Albums", "albums", &s.albums, SearchGroup::Albums),
                    3 => ("Playlists", "playlists", &s.playlists, SearchGroup::Playlists),
                    4 => ("Profiles", "profiles", &s.profiles, SearchGroup::Profiles),
                    5 => ("Artists", "artists", &s.artists, SearchGroup::Artists),
                    7 => ("Audiobooks", "audiobooks", &s.audiobooks, SearchGroup::Audiobooks),
                    _ => ("Authors", "authors", &s.authors, SearchGroup::Authors),
                };
                if cards.is_empty() {
                    return self.empty_filter(ui, filter);
                }
                self.tile_grid(ui, key, cards, Some(label));
                self.search_more(ui, &route, s, group);
            }
        }
    }
    /// The end of an endless list: loads the next page before the reader gets
    /// here, and shows progress or a way to try again.
    fn search_more(&mut self, ui: &mut Ui, route: &Route, s: &SearchData, group: SearchGroup) {
        if !s.next.contains_key(&group) {
            return;
        }
        let a = row(ui, 64.);
        let key = (route.clone(), group);
        if let Some(e) = self.v.search_errors.get(&key).copied() {
            text(
                ui,
                sub(a, 0., 12., a.width() - 140., 40.),
                e,
                14.,
                Weight::Medium,
                MUTED,
            );
            let b = sub(a, a.width() - 122., 13., 122., 38.);
            if pill(
                ui,
                ("search-retry", group),
                b,
                tr("Try again"),
                Some(Icon::Repeat),
                false,
            ) {
                self.v.search_errors.remove(&key);
                self.load_more(route, s, group)
            }
            return;
        }
        if a.top() - ui.clip.bottom() < ui.clip.height() * 2. {
            self.load_more(route, s, group)
        }
        if a.intersects(&ui.clip) {
            spinner(ui, a.center(), 0.8)
        }
    }
    fn load_more(&mut self, route: &Route, s: &SearchData, group: SearchGroup) {
        let (Route::Search(q), Some(&offset)) = (route, s.next.get(&group)) else {
            return;
        };
        let key = (route.clone(), group);
        if self.v.rendering_old
            || self.v.search_errors.contains_key(&key)
            || !self.v.search_loading.insert(key)
        {
            return;
        }
        self.jobs
            .search_more(route.clone(), q.clone(), group, offset)
    }
    fn best_results(&mut self, ui: &mut Ui, s: &SearchData, kinds: &[(&'static str, &Vec<Card>)]) {
        let best = s.top.as_ref().map(|t| match t {
            TopResult::Card(c) => c.clone(),
            TopResult::Track(t) => as_card(t),
        });
        let songs = |limit| Rows { name: tr("Search"), uri: "", tracks: &s.tracks, order: None, own: None, limit, art: true };
        let row_h = self.look.row;
        if let (true, Some(c), false) = (ui.available_width() >= 760., &best, s.tracks.is_empty()) {
            let n = s.tracks.len().min(4);
            let left = 296.;
            // `rows` shows its column names above this width. The card ends where four rows end.
            let names = if css::spotify() { 36. } else if ui.available_width() - left - 24. > 640. { 26. } else { 0. };
            let tall = names + 4. * row_h - 2.;
            let a = row(ui, 40. + (names + n as f32 * row_h).max(tall));
            text(ui, sub(a, 0., 0., left, 32.), tr("Best match"), section_size(), Weight::Bold, WHITE);
            self.best(ui, sub(a, 0., 40., left, tall), c);
            ui.in_rect("songs", sub(a, left + 24., 0., a.width() - left - 24., a.height()), |ui| {
                ui.spacing = 0.;
                section_title(ui, tr("Songs"));
                ui.space(8.);
                self.rows(ui, songs(4))
            });
        } else {
            if let Some(c) = &best {
                section_title(ui, tr("Best match"));
                ui.space(8.);
                let a = row(ui, 128.);
                self.best(ui, a, c);
                ui.space(20.);
            }
            if !s.tracks.is_empty() {
                section_title(ui, tr("Songs"));
                ui.space(8.);
                self.rows(ui, songs(5))
            }
        }
        for (label, cards) in kinds {
            // The best match is on the page already.
            let only = cards.len() == 1 && best.as_ref().is_some_and(|b| b.uri == cards[0].uri);
            if !only {
                self.shelf_strip(ui, label, cards);
            }
        }
    }
    fn no_results(&mut self, ui: &mut Ui) {
        lower(ui);
        let title = tf(
            "Nothing found for “{query}”",
            &[("query", &ellipsize(self.v.query.trim(), 40))],
        );
        if state(ui, Icon::Search, &title, tr("Check the spelling, or paste a Spotify link"), Some((tr("Clear search"), Icon::Close))) {
            self.v.query.clear();
            self.v.focus_search = true;
            self.route = Route::Search(String::new());
            let r = self.route.clone();
            self.ensure(&r)
        }
    }
    fn best(&mut self, ui: &mut Ui, b: Rect, c: &Card) {
        let tall = b.height() > 160.;
        let z = if tall { b.height() - 96. } else { 96. };
        let art = sub(b, 16., 16., z, z);
        self.card(ui, "best", b, c, self.card_target(c), (art, c.round), |d, ui, r, h| {
            ui.painter().fill(b, 20., Color::white(0.07 + 0.05 * h));
            d.cover(ui, art, &c.art, c.round, fallback(c));
            let (x, y, w) = if tall { (16., z + 24., b.width() - 32. - 52. * h) } else { (132., 34., b.width() - 148. - 60. * h) };
            text(ui, sub(b, x, y, w, 30.), item_title(&c.uri, &c.title), 22., Weight::Bold, WHITE);
            text(ui, sub(b, x, y + 30., w, 20.), &i18n::subtitle(&strip_html(&c.subtitle)), 14., Weight::Regular, MUTED);
            d.card_play(ui, r.id, sub(b, b.width() - 60., if tall { b.height() - 60. } else { 42. }, 44., 44.), c, h.max(d.plays(c)))
        })
    }

    // ----- cards -----

    /// What every card does: opens, plays, shows its menu. `draw` paints it and returns whether
    /// its play button was pressed. `art` is where the cover starts when the page opens.
    fn card(&mut self, ui: &mut Ui, key: impl Hash, b: Rect, c: &Card, menu: Menu, art: (Rect, bool), draw: impl FnOnce(&mut Self, &mut Ui, &Response, f32) -> bool) {
        self.v.right_targets.push((b, menu.clone()));
        let (r, _) = hit(ui, key, b, item_title(&c.uri, &c.title));
        let inside = r.held || r.hovered || self.over(ui, b);
        let h = ui.ctx.animate_bool(r.id.with("inside"), inside, Tuning::SNAP).clamp(0., 1.);
        if draw(self, ui, &r, h) {
            self.choose(ui.ctx, c, true)
        } else if r.clicked() {
            if !self.morph_card(c, art, fallback(c)) {
                self.choose(ui.ctx, c, false)
            }
        } else if r.secondary_clicked {
            self.popup(ui.ctx, menu)
        }
    }
    /// Cover, title and subtitle. `b` is as wide as the cover and 46 taller.
    pub fn tile(&mut self, ui: &mut Ui, key: impl Hash, b: Rect, c: &Card, menu: Menu) {
        let w = b.width();
        let art = sub(b, 0., 0., w, w);
        self.card(ui, key, b, c, menu, (art, c.round), |d, ui, r, h| {
            let (down, flat) = (press(ui, r), css::spotify());
            if flat {
                ui.painter().fill(b.expand(12.), 6., Color::white(0.08 * h))
            }
            let (size, weight, small) = if flat { (14.5, Weight::Regular, 12.5) } else { (14.5, Weight::Semibold, 13.) };
            d.cover(ui, art.shrink(down * 2.), &c.art, c.round, fallback(c));
            let on = d.audio.is_context_active(&c.uri);
            text(ui, sub(b, 1., w + 7., w - 2., 21.), item_title(&c.uri, &c.title), size, weight, if on { accent_color() } else { WHITE });
            text(ui, sub(b, 1., w + 27., w - 2., 19.), &i18n::subtitle(&strip_html(&c.subtitle)), small, Weight::Regular, MUTED);
            let z = (w * 0.26).clamp(36., 48.);
            let shown = h.max(d.plays(c));
            // It rises into its place there.
            let rise = if flat { 8. * (1. - shown) } else { 0. };
            d.card_play(ui, r.id, sub(b, w - z - 9., w - z - 9. + rise, z, z), c, shown)
        })
    }
    /// A compact card: cover, name, one grey line. It is the `n`-th on its page, where the same
    /// one may come again, and `on` marks what is playing.
    fn entry(&mut self, ui: &mut Ui, n: usize, b: Rect, c: &Card, on: bool) {
        let flat = css::spotify();
        let art = if flat { sub(b, 0., 0., b.height(), b.height()) } else { sub(b, 4., 4., ENTRY - 8., ENTRY - 8.) };
        self.card(ui, ("entry", n, &c.uri), b, c, self.card_target(c), (art, false), |d, ui, r, h| {
            ui.painter().fill(b, if flat { 4. } else { 10. }, Color::white(if flat { 0.1 + 0.1 * h } else { 0.07 + 0.06 * h }));
            // Square for artists too, so a grid of these keeps one left edge.
            d.cover(ui, art, &c.art, false, fallback(c));
            let w = b.width() - 82. - 44. * h.max(on as u8 as f32);
            // In the history a song and its album may lie side by side.
            let line = !flat || matches!(d.route, Route::Recents(_));
            let (x, y, weight) = (if flat { 76. } else { 72. }, if line { 10. } else { 21. }, if flat { Weight::Bold } else { Weight::Semibold });
            let w = w + 72. - x;
            text(ui, sub(b, x, y, w, 22.), item_title(&c.uri, &c.title), if flat { 12.5 } else { 15. }, weight, if on { accent_color() } else { WHITE });
            if line {
                text(ui, sub(b, x, 33., w, 19.), &i18n::subtitle(&strip_html(&c.subtitle)), if flat { 11.5 } else { 13. }, Weight::Regular, MUTED)
            }
            let a = sub(b, b.width() - 48., 14., 36., 36.);
            if on && h < 0.99 {
                let old = ui.opacity;
                ui.opacity *= 1. - h;
                bars(ui, a.center(), 15., d.audio.is_playing());
                ui.opacity = old;
            }
            d.card_play(ui, r.id, a, c, h)
        })
    }
    fn shelf_strip(&mut self, ui: &mut Ui, title: &str, cards: &[Card]) -> bool {
        self.shelf_strip_with(ui, title, None, cards)
    }
    fn shelf_strip_with(&mut self, ui: &mut Ui, title: &str, subtitle: Option<&str>, cards: &[Card]) -> bool {
        if cards.is_empty() {
            return false;
        }
        ui.space(17.);
        // Up to the glass on both sides, where the scroll area of the page ends.
        let (x, clip) = (ui.next_pos().x, ui.clip);
        let rest = if css::spotify() { 0. } else { 6. };
        let bleed = (x - clip.left() - rest, clip.right() - x - ui.available_width() - rest);
        ui.spacing = 8.;
        let near = self.strip(ui, title, subtitle, cards, self.look.card, bleed);
        ui.spacing = 0.;
        near
    }
    /// Opens all cards of a shelf on their own page.
    fn open_cards_page(&mut self, ctx: &mut Context, title: &str, subtitle: Option<&str>, cards: &[Card]) {
        self.v.card_seq = self.v.card_seq.wrapping_add(1);
        let route = Route::Cards(format!("cards-{}", self.v.card_seq));
        self.pages.insert(
            route.clone(),
            Arc::new(Page::Cards(CardPage {
                title: title.to_string(),
                subtitle: subtitle.unwrap_or("").to_string(),
                cards: cards.to_vec(),
            })),
        );
        self.go(route);
        ctx.request_repaint();
    }
    fn cards_page(&mut self, ui: &mut Ui, p: &CardPage) {
        ui.spacing = 0.;
        let title = row(ui, 36.);
        text(ui, title, &p.title, section_size(), Weight::Bold, WHITE);
        if !p.subtitle.is_empty() {
            let sub = row(ui, 22.);
            text(ui, sub, &p.subtitle, 12.5, Weight::Regular, MUTED);
        }
        ui.space(20.);
        if p.cards.is_empty() {
            return;
        }
        let gap = self.look.space.max(16.);
        let w = ui.available_width();
        let cols = ((w + gap) / (self.look.card + gap)).floor().max(2.) as usize;
        let cell_w = ((w - gap * (cols.saturating_sub(1)) as f32) / cols as f32).max(80.);
        let tile_h = cell_w + 46.;
        for (i, b) in cells(ui, p.cards.len(), cols, vec2(gap, gap + 10.), tile_h) {
            let c = &p.cards[i];
            self.tile(ui, ("cards-page", i), b, c, self.card_target(c));
        }
        ui.space(28.);
    }
    /// Drag and momentum scrolling for a horizontal shelf. Returns its current offset.
    fn strip_scroll(&mut self, ui: &mut Ui, key: &str, view: Rect, max: f32) -> f32 {
        let mut x = scroll_offset(ui, "strip").x;
        let time = ui.ctx.time;
        let dt = ui.ctx.dt;
        let pointer = ui.ctx.input.pointer;
        let down = ui.ctx.input.down;
        let pressed = ui.ctx.input.pressed;
        let origin = ui.ctx.input.press_origin;
        if let Some(mut inertia) = self.v.strip_inertia.take() {
            if inertia.key != key {
                self.v.strip_inertia = Some(inertia);
            } else if (x - inertia.scroll).abs() > 0.5 {
                // Scrolled elsewhere (wheel or arrows) while coasting.
            } else if max > 1.0 && !ui.ctx.theme.reduce_motion {
                let moved = inertia.step(dt, max);
                if moved != x {
                    x = moved;
                    set_scroll_offset(ui, "strip", vec2(x, 0.0));
                    ui.ctx.request_repaint();
                }
                if inertia.moving() {
                    ui.ctx.request_repaint();
                    self.v.strip_inertia = Some(inertia);
                }
            }
        }
        if down {
            if let Some(p) = pointer {
                if let Some(drag) = self.v.strip_drag.as_mut().filter(|d| d.key == key) {
                    if !drag.active {
                        let (dx, dy) = (p.x - drag.origin.x, p.y - drag.origin.y);
                        if dx.abs() > 6.0 && dx.abs() >= dy.abs() * 0.8 && max > 1.0 {
                            drag.active = true;
                            drag.start_scroll = x;
                            drag.last_x = p.x;
                            drag.last_time = time;
                            drag.velocity = 0.0;
                            ui.ctx.cancel_press();
                        }
                    }
                    if drag.active {
                        let nx = (drag.start_scroll - (p.x - drag.origin.x)).clamp(0.0, max);
                        let dx = p.x - drag.last_x;
                        if dx.abs() > 0.01 && dt > 0.0001 {
                            let inst = -dx / dt;
                            drag.velocity = drag.velocity * 0.4 + inst * 0.6;
                            drag.last_x = p.x;
                            drag.last_time = time;
                        }
                        x = nx;
                        set_scroll_offset(ui, "strip", vec2(nx, 0.0));
                        ui.ctx.request_repaint();
                    }
                } else if pressed
                    && max > 1.0
                    && origin.x >= view.left()
                    && origin.x <= view.right()
                    && origin.y >= view.top()
                    && origin.y <= view.bottom() - 14.0
                    && self.over(ui, view)
                {
                    if self.v.strip_inertia.as_ref().is_some_and(|i| i.key == key) {
                        self.v.strip_inertia = None;
                    }
                    self.v.strip_drag = Some(StripDrag {
                        key: key.to_string(),
                        active: false,
                        origin,
                        start_scroll: x,
                        last_x: origin.x,
                        last_time: time,
                        velocity: 0.0,
                    });
                }
            }
        } else if self.v.strip_drag.as_ref().is_some_and(|d| d.key == key) {
            if let Some(drag) = self.v.strip_drag.take().filter(|d| d.active) {
                x = scroll_offset(ui, "strip").x;
                let velocity = if time - drag.last_time <= 0.12 {
                    drag.velocity.clamp(-6000.0, 6000.0)
                } else {
                    0.0
                };
                if velocity.abs() > 20.0 && max > 1.0 && !ui.ctx.theme.reduce_motion {
                    self.v.strip_inertia = Some(StripInertia {
                        key: key.to_string(),
                        scroll: x,
                        velocity,
                    });
                    ui.ctx.request_repaint();
                }
            }
        } else if self.v.strip_drag.as_ref().is_some_and(|d| !d.active) {
            self.v.strip_drag = None;
        }
        x
    }
    /// A titled row of tiles that scrolls sideways. `bleed` lets it run past the column on both sides.
    /// Returns whether the row is scrolled all the way to its end.
    fn strip(&mut self, ui: &mut Ui, title: &str, subtitle: Option<&str>, cards: &[Card], w: f32, bleed: (f32, f32)) -> bool {
        let gap = self.look.space;
        // Tiles there light up a little past their edge.
        let pad = if css::spotify() { 9. } else { 0. };
        let head_h = if subtitle.is_some() { 48. } else { 34. };
        let head = row(ui, head_h);
        let a = row(ui, w + 50. + pad * 2.);
        if !head.union(a).intersects(&ui.clip) {
            return false;
        }
        let mut near = false;
        text(ui, sub(head, 0., 0., head.width() - 96., 32.), tr(title), section_size(), Weight::Bold, WHITE);
        if let Some(note) = subtitle {
            text(ui, sub(head, 0., 28., head.width() - 96., 20.), note, 11.5, Weight::Regular, MUTED);
        }
        let all_label = tr("Show all");
        let all_w = ui.ctx.measure(all_label, 12.5, Weight::Semibold).x + 12.;
        let all_rect = sub(head, head.width() - all_w, if subtitle.is_some() { 12. } else { 4. }, all_w, 28.);
        let (all_hit, all_hover) = hit(ui, ("strip-all", title), all_rect, all_label);
        text(ui, all_rect, all_label, 12.5, Weight::Semibold, MUTED.lerp(WHITE, all_hover));
        let mut open_all = false;
        if all_hit.clicked() {
            open_all = true;
        }
        let content = cards.len() as f32 * (w + gap) - gap;
        let view = rect(a.left() - bleed.0, a.top(), a.width() + bleed.0 + bleed.1, a.height());
        let max = (content - a.width()).max(0.);
        ui.in_rect(("strip", title), view, |ui| {
            self.strip_scroll(ui, title, view, max);
            ScrollArea::horizontal().id("strip").height(view.height()).show(ui, |ui| {
                ui.spacing = 0.;
                let area = ui.allocate(vec2(content + bleed.0 + bleed.1, view.height()));
                for (i, c) in cards.iter().enumerate() {
                    let b = sub(area, bleed.0 + i as f32 * (w + gap), pad, w, w + 46.);
                    if b.intersects(&ui.clip) {
                        self.tile(ui, i, b, c, self.card_target(c))
                    }
                }
            });
            let x = scroll_offset(ui, "strip").x;
            near = x > 1.
                && content > a.width()
                && x + a.width() >= content - 4. * (w + gap);
            if max > 1. {
                let hovered = self.over(ui, view) || self.v.strip_drag.as_ref().is_some_and(|d| d.key == title && d.active);
                let arrows_id = ui.make_id(("strip-arrows", title));
                let shown = ui.ctx.animate_bool(arrows_id, hovered, Tuning::SNAP);
                if shown > 0.01 {
                    if shown < 0.999 && hovered {
                        ui.ctx.request_repaint();
                    }
                    let cy = view.top() + pad + w * 0.5;
                    let page = ((a.width() + gap) / (w + gap)).floor().max(1.) * (w + gap);
                    if x > 1. {
                        let b = rect(view.left() + 8., cy - 18., 36., 36.);
                        let (r, hv) = hit(ui, ("strip-prev", title), b, tr("Scroll left"));
                        ui.painter().fill(b, Corner::Capsule, Color::black(0.6 + 0.2 * hv).fade(shown));
                        ui.painter().icon(b.center(), 18., Icon::ChevronLeft, Color::white(0.72 + 0.28 * hv).fade(shown));
                        if r.clicked() {
                            scroll_to(ui, "strip", vec2((x - page).clamp(0., max), 0.))
                        }
                    }
                    if x < max - 1. {
                        let b = rect(view.right() - 44., cy - 18., 36., 36.);
                        let (r, hv) = hit(ui, ("strip-next", title), b, tr("Scroll right"));
                        ui.painter().fill(b, Corner::Capsule, Color::black(0.6 + 0.2 * hv).fade(shown));
                        ui.painter().icon(b.center(), 18., Icon::ChevronRight, Color::white(0.72 + 0.28 * hv).fade(shown));
                        if r.clicked() {
                            scroll_to(ui, "strip", vec2((x + page).clamp(0., max), 0.))
                        }
                    }
                }
            }
        });
        if open_all {
            self.open_cards_page(ui.ctx, title, subtitle, cards);
        }
        near
    }
    /// The pointer is over `a` and nothing floats in between, whichever widget inside takes the press.
    pub fn over(&self, ui: &Ui, a: Rect) -> bool {
        let above = |p| {
            self.v.menu.is_some()
                || [Self::sort_id(), Self::more_id()].iter().any(|id| ui.ctx.popup_open(*id))
                || self.v.search_history_open
                || self.v.floating.iter().any(|r| r.contains(p))
                || self.dj.open && self.dj.bounds.contains(p)
        };
        inside(ui, a) && !ui.ctx.input.pointer.is_some_and(above)
    }
    pub fn heart(&mut self, ui: &mut Ui, key: impl Hash, a: Rect, t: &Track, shown: f32) {
        if local_files::is_local_uri(&t.uri) || t.narration.is_some() {
            return;
        }
        let on = self.saved(&t.uri);
        let (r, h) = hit(ui, key, a, if on { tr("Remove from Liked Songs") } else { tr("Add to Liked Songs") });
        if css::spotify() {
            let c = if on { accent_color() } else { muted_color().lerp(text_color(), h).fade(shown.max(h)) };
            ui.painter().icon(a.center(), 18., if on { Icon::CheckCircle } else { Icon::PlusCircle }, c);
            if r.clicked() {
                self.like(ui.ctx, t)
            }
            return;
        }
        let c = if on { PINK.fade(0.86 + 0.14 * h) } else { muted_color().lerp(WHITE, h).fade(shown.max(h)) };
        let d = press(ui, &r);
        ui.painter().icon(a.center(), 17. + h - d * 2., Icon::Heart, c);
        if r.clicked() {
            self.like(ui.ctx, t)
        }
    }
    /// Artist names as links. Returns whether one of them took a right click.
    pub fn artist_line(&mut self, ui: &mut Ui, id: Id, a: Rect, t: &Track, size: f32) -> bool {
        self.artist_line_in(ui, id, a, t, size, Weight::Regular, MUTED)
    }
    pub fn artist_line_in(&mut self, ui: &mut Ui, id: Id, a: Rect, t: &Track, size: f32, weight: Weight, color: Color) -> bool {
        let mut targets = Vec::new();
        let hit = artist_links(ui, id, a, &t.artists, &t.artist_names, size, weight, color, &mut targets);
        for (r, artist) in targets {
            self.v.right_targets.push((r, Menu::artist(artist)));
        }
        match hit {
            Some(h) if h.secondary => {
                self.popup(ui.ctx, Menu::artist(h.artist));
                true
            }
            Some(h) => {
                self.v.expanded = false;
                self.open(ui.ctx, &h.artist.uri);
                false
            }
            None => false,
        }
    }

    // ----- the cover that flies from a card to the page it opens -----

    fn morph_hides_hero(&self, now: f64) -> bool {
        self.v.cover_morph.as_ref().is_some_and(|m| {
            if m.reverse {
                self.v.rendering_old
            } else if !self.v.rendering_old && m.dest_route == self.route {
                let x = if m.at >= 0. {
                    ((now - m.at).max(0.) / MORPH_DURATION).clamp(0., 1.) as f32
                } else {
                    0.
                };
                let fade = if self.v.page_in_at > 0. {
                    ((now - self.v.page_in_at) / MORPH_DURATION).clamp(0., 1.) as f32
                } else {
                    x
                };
                fade < 0.999
            } else {
                false
            }
        })
    }
    pub(crate) fn morph_open_overlay(
        &mut self,
        route: Route,
        art: ImageSet,
        round: bool,
        fallback: Icon,
        from: Rect,
    ) -> bool {
        self.morph_open(route, art, round, fallback, from, false)
    }
    fn morph_open(
        &mut self,
        route: Route,
        art: ImageSet,
        round: bool,
        fallback: Icon,
        from: Rect,
        remember: bool,
    ) -> bool {
        if route.uri() == rustify_core::dj::URI {
            return false;
        }
        if !matches!(route, Route::Item(_, _) | Route::User(_)) || route == self.route {
            return false;
        }
        let origin = self.route.clone();
        let round = [round, matches!(route, Route::User(_)) || route.uri().starts_with("spotify:artist:")];
        self.v.cover_morph = Some(CoverMorph {
            art: art.clone(),
            round,
            fallback,
            from,
            to: Rect::default(),
            dest_route: route.clone(),
            at: -1.,
            reverse: false,
        });
        self.v.morph_back = remember.then(|| MorphBack {
            origin,
            dest: route.clone(),
            art,
            round,
            fallback,
            card: from,
            hero: None,
        });
        self.v.next_transition = Some(Transition::Morph);
        self.go(route);
        true
    }
    fn morph_card(
        &mut self,
        c: &Card,
        (cover, round): (Rect, bool),
        fallback: Icon,
    ) -> bool {
        if c.track.is_some() {
            return false;
        }
        let Some(route) = Route::link(&c.uri) else {
            return false;
        };
        if !matches!(route, Route::Item(_, _) | Route::User(_)) || route == self.route {
            return false;
        }
        if let Route::Search(q) = &self.route {
            let q = q.clone();
            self.extra.remember(&q);
            self.remember_history(recent_item_from_card(c));
        }
        self.morph_open(route, c.art.clone(), round, fallback, cover, true)
    }
    pub(crate) fn draw_cover_morph(
        &mut self,
        ui: &mut Ui,
        body: Option<Rect>,
        hero: Rect,
        page_ready: bool,
        scroll_y: f32,
    ) {
        if self.extra.reduce {
            self.v.cover_morph = None;
            return;
        }
        if let Some(m) = &mut self.v.cover_morph {
            if m.at < 0. {
                m.at = ui.ctx.time;
            }
            if !m.reverse && m.to.width() < 1. {
                m.to = hero;
            }
        } else {
            return;
        }
        let m = self.v.cover_morph.clone().unwrap();
        let target = if m.reverse {
            m.to
        } else {
            m.to.translate(vec2(0., -scroll_y))
        };
        let x = ((ui.ctx.time - m.at).max(0.) / MORPH_DURATION).clamp(0., 1.) as f32;
        let late_page = self.v.page_in_at > 0.0;
        let fade_t = if page_ready {
            if late_page {
                ((ui.ctx.time - self.v.page_in_at) / MORPH_DURATION).clamp(0., 1.) as f32
            } else {
                x
            }
        } else {
            0.
        };
        if page_ready && late_page && fade_t < 1. {
            ui.ctx.request_repaint();
        }
        if x < 1. {
            ui.ctx.request_repaint();
        }
        let e = 1. - (1. - x).powi(3);
        let lerp = |a: f32, b: f32| a + (b - a) * e;
        let a = Rect {
            min: vec2(lerp(m.from.min.x, target.min.x), lerp(m.from.min.y, target.min.y)),
            max: vec2(lerp(m.from.max.x, target.max.x), lerp(m.from.max.y, target.max.y)),
        };
        let [from, to] = m.round.map(|r| r as u8 as f32);
        if let Some(body) = body {
            let old_clip = ui.clip;
            let old_mask = ui.mask;
            let view = Rect {
                min: vec2(body.min.x - 30., body.min.y),
                max: vec2(body.max.x + 30., body.max.y),
            };
            ui.clip = old_clip.intersect(view);
            ui.mask = ui.painter().add_mask(
                view,
                0.,
                false,
                rust_glass::paint::Feather {
                    top: 14.,
                    ..Default::default()
                },
            );
            self.morph_cover(ui, a, &m.art, lerp(from, to), m.fallback, 1.);
            ui.clip = old_clip;
            ui.mask = old_mask;
        } else {
            self.morph_cover(ui, a, &m.art, lerp(from, to), m.fallback, 1.);
        }
    }

    // ----- opening and playing -----

    fn choose(&mut self, ctx: &mut Context, c: &Card, autoplay: bool) {
        if rustify_core::dj::is_uri(&c.uri) {
            if autoplay {
                self.play_route(ctx, Route::item(rustify_core::dj::URI));
            } else {
                self.open_dj_checked(ctx);
            }
            return;
        }
        if let Route::Search(q) = &self.route {
            let q = q.clone();
            self.extra.remember(&q);
            self.remember_history(recent_item_from_card(c));
        }
        if let Some(t) = &c.track {
            if self.current(&t.uri) {
                if self.v.recent_start.as_ref().is_some_and(|(uri, at)| uri == &t.uri && ctx.time - *at < 0.45) {
                    return;
                }
                self.toggle()
            } else if self.track_blocked(t) {
                ctx.toast(Some(Icon::Warning), tr("This artist is blocked."));
            } else {
                let page = self.pages.get(&self.route).cloned();
                let context =
                    page.as_deref()
                        .and_then(Page::playback)
                        .and_then(|(label, uri, tracks)| {
                            let idx = tracks.iter().position(|x| x.uri == t.uri)?;
                            (tracks.len() > 1)
                                .then(|| (label.to_string(), uri.to_string(), tracks.to_vec(), idx))
                        });
                self.v.recent_start = Some((t.uri.clone(), ctx.time));
                if let Some((label, uri, ts, idx)) = context {
                    self.start(&label, &uri, &ts, idx);
                } else {
                    self.single(t);
                }
            }
        } else if autoplay {
            if self.current(&c.uri) {
                // Its button says Pause, also when the song came from a list.
                self.toggle()
            } else if let Some(r) = Route::link(&c.uri) {
                self.play_route(ctx, r)
            } else if c.uri.starts_with("spotify:author:") || c.uri.starts_with("spotify:genre:") {
                self.go(Route::Search(c.title.clone()))
            } else {
                self.open(ctx, &c.uri)
            }
        } else if c.uri.starts_with("spotify:author:") || c.uri.starts_with("spotify:genre:") {
            self.go(Route::Search(c.title.clone()));
        } else {
            self.open(ctx, &c.uri)
        }
    }
    /// 1 while the card plays, 0 otherwise.
    fn plays(&self, c: &Card) -> f32 {
        self.playing(if is_liked(&c.uri) { LIKED } else { &c.uri }) as u8 as f32
    }
    /// The play button of a card, as visible as `shown` says.
    fn card_play(&self, ui: &mut Ui, id: Id, b: Rect, c: &Card, shown: f32) -> bool {
        // Register the same target on every frame, even when the overlay is transparent.
        let u = if is_liked(&c.uri) { LIKED } else { &c.uri };
        let busy = self.v.pending_play.as_ref().is_some_and(|r| r.uri() == u);
        let old = ui.opacity;
        let key = id.with("play-overlay");
        if !busy {
            ui.opacity *= shown
        }
        let clicked = play(ui, key, b, self.plays(c) > 0., busy);
        ui.opacity = old;
        clicked
    }
    fn card_target(&self, c: &Card) -> Menu {
        if let Some(t) = &c.track {
            Menu::track(t.clone(), None)
        } else if c.kind == EntityKind::Artist || c.uri.starts_with("spotify:artist:") {
            Menu::artist(ArtistRef {
                uri: c.uri.clone(),
                name: c.title.clone(),
            })
        } else {
            Menu::Details(c.uri.clone(), c.title.clone(), false)
        }
    }
}
#[test]
fn play_target_survives_hover_and_press() {
    use rust_glass::input::Event::*;
    let mut ctx = Context::new();
    let mut clicks = 0;
    for n in 0..90 {
        let events = match n {
            1 => vec![PointerMoved(vec2(60., 50.))],
            21 => vec![PointerMoved(vec2(170., 50.))],
            60 => vec![PointerDown],
            70 => vec![PointerUp],
            _ => vec![],
        };
        ctx.begin_frame(vec2(400., 200.), 1., n as f64 / 60., &events);
        let a = rect(20., 20., 180., 60.);
        region(&mut ctx, "page", a, |ui| {
            let (r, _) = hit(ui, "song", a, "Song");
            let over = inside(ui, a);
            let h = ui.ctx.animate_bool(r.id.with("inside"), over, Tuning::SNAP);
            assert!(!r.clicked());
            if n > 22 {
                assert!(h > 0.95)
            }
            if play(
                ui,
                r.id.with("play-overlay"),
                rect(150., 30., 40., 40.),
                false,
                false,
            ) {
                clicks += 1
            }
        });
        ctx.end_frame()
    }
    assert_eq!(clicks, 1)
}

#[test]
fn what_plays_is_marked_once_in_the_history() {
    let items: Vec<_> = ["spotify:track:a", LIKED_SONGS_URI, "spotify:track:b", LIKED_SONGS_URI, "spotify:track:a", "spotify:album:x"]
        .map(|uri| RecentItem { uri: uri.into(), ..Default::default() })
        .into();
    assert_eq!(playing_now(&items, "spotify:track:a", LIKED), Some(0), "the last play of the song");
    assert_eq!(playing_now(&items, "spotify:track:new", LIKED), Some(1), "the list when the song is not there");
    assert_eq!(playing_now(&items, "spotify:track:new", ""), None);
    assert_eq!(playing_now(&items, "", ""), None);
}
#[test]
fn a_page_with_missing_fields_shows_only_what_is_known() {
    let tracks = vec![Track { uri: "spotify:track:x".into(), ..Default::default() }];
    let page = Page::Album(AlbumPage { tracks, ..Default::default() });
    let h = Head::of(&page).unwrap();
    assert_eq!(h.title, "Untitled");
    assert_eq!(h.facts, ["1 song"]);
    let owned = |owner: &str| Page::List(PlaylistPage { title: "Mix".into(), owner: owner.into(), ..Default::default() });
    assert_eq!(Head::of(&owned("Loop Collective")).unwrap().owner, "Loop Collective");
    assert_eq!(Head::of(&owned("31abcdefghijklmnopqrstuvw0xy")).unwrap().owner, "");
    assert!(Head::of(&owned("You")).unwrap().own);
}
#[test]
fn a_day_reads_like_one() {
    assert_eq!(day("2026-12-02T19:00:00Z", false), "December 2");
    assert_eq!(day("2024-01-31", true), "January 31, 2024");
    assert_eq!(day("2026-13-02", false), "");
    assert_eq!(day("", true), "");
}
#[test]
fn the_flying_cover_lands_where_the_head_draws_it() {
    let body = rect(328., 0., 988., 844.);
    assert_eq!(Desk::hero_slot(body, 24.), rect(328., 24., HEAD, HEAD));
    // A very wide page keeps its left edge.
    let wide = rect(0., 0., PAGE + 200., 900.);
    assert_eq!(Desk::hero_slot(wide, 0.).left(), 0.);
    assert_eq!(Desk::hero_slot(rect(0., 0., TIGHT - 1., 500.), 0.).width(), TIGHT_HEAD);
}
