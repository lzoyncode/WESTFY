use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Height of the download status above the open library.
pub const DOWNLOAD_HEADER: f32 = 44.;

pub struct ActiveDownload {
    pub uri: String,
    pub title: String,
    pub done: usize,
    pub total: usize,
    pub canceling: bool,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct ExportRequest {
    pub tracks: Vec<Track>,
    pub folder: PathBuf,
    pub source: String,
}

#[derive(Clone)]
pub struct ExportPick {
    pub tracks: Vec<Track>,
    pub source: String,
}

pub struct ActiveExport {
    pub id: u64,
    pub current: String,
    pub done: usize,
    pub total: usize,
    pub source: String,
    pub canceling: bool,
    pub cancel: Arc<AtomicBool>,
}

pub fn default_download_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(dir) = crate::setup::downloads_dir() {
        return dir;
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let path = PathBuf::from(profile);
        if path.is_dir() {
            return path.join("Downloads");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let path = PathBuf::from(home);
        if path.is_dir() {
            return path.join("Downloads");
        }
    }
    user_data::data_dir().join("Downloads")
}

pub fn can_download(track: &Track) -> bool {
    track.playable
        && !track.uri.is_empty()
        && track.uri.starts_with("spotify:")
        && !local_files::is_local_uri(&track.uri)
}

fn downloadable_tracks(tracks: Vec<Track>) -> Vec<Track> {
    let mut seen = HashSet::new();
    tracks
        .into_iter()
        .filter(can_download)
        .filter(|t| seen.insert(t.uri.clone()))
        .collect()
}

impl Desk {
    pub fn download_dir(&self) -> PathBuf {
        self.extra
            .download_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_download_dir)
    }

    pub fn pick_download_folder(&mut self, ctx: &mut Context, pending: Option<ExportPick>) {
        self.v.pending_download_pick = pending;
        self.jobs.pick_download_folder();
        ctx.request_repaint();
    }

    pub fn picked_download_folder(&mut self, ctx: &mut Context, path: Option<String>) {
        let pending = self.v.pending_download_pick.take();
        let Some(path) = path.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) else {
            return;
        };
        self.extra.download_dir = Some(path.clone());
        self.save();
        if let Some(pick) = pending {
            self.start_export(ctx, pick.tracks, pick.source, Some(PathBuf::from(path)));
        } else {
            ctx.request_repaint();
        }
    }

    pub fn start_export(
        &mut self,
        ctx: &mut Context,
        tracks: Vec<Track>,
        source: String,
        folder: Option<PathBuf>,
    ) {
        let tracks = downloadable_tracks(tracks);
        if tracks.is_empty() {
            ctx.toast(Some(Icon::Info), tr("No playable tracks to download."));
            return;
        }
        let folder = folder.unwrap_or_else(|| self.download_dir());
        let request = ExportRequest {
            tracks,
            folder,
            source,
        };
        if self.v.export.is_some() {
            self.v.export_queue.push(request);
            ctx.toast(Some(Icon::Download), tr("Added to download queue"));
            ctx.request_repaint();
            return;
        }
        self.begin_export(ctx, request);
    }

    fn begin_export(&mut self, ctx: &mut Context, request: ExportRequest) {
        let id = self.v.export_seq.wrapping_add(1);
        self.v.export_seq = id;
        let cancel = Arc::new(AtomicBool::new(false));
        let first = request
            .tracks
            .first()
            .map_or_else(String::new, |t| t.title.clone());
        let title = if request.tracks.len() == 1 {
            first.clone()
        } else {
            tf("{count} tracks", &[("count", &request.tracks.len().to_string())])
        };
        let total = request.tracks.len();
        self.v.export = Some(ActiveExport {
            id,
            current: first,
            done: 0,
            total,
            source: request.source,
            canceling: false,
            cancel: cancel.clone(),
        });
        self.jobs.export_tracks(
            id,
            request.tracks,
            request.folder.to_string_lossy().into_owned(),
            cancel,
            self.extra.download_quality,
        );
        let msg = if title.is_empty() {
            tr("Downloading…").to_string()
        } else {
            tf("Downloading {name}", &[("name", &title)])
        };
        ctx.toast(Some(Icon::Download), &msg);
        ctx.request_repaint();
    }

    pub fn cancel_export(&mut self, ctx: &mut Context) {
        self.v.export_queue.clear();
        if let Some(job) = self.v.export.as_mut().filter(|j| !j.canceling) {
            job.canceling = true;
            job.cancel.store(true, Ordering::Relaxed);
            ctx.request_repaint();
        }
    }

    pub fn export_progress(
        &mut self,
        ctx: &mut Context,
        id: u64,
        title: &str,
        done: usize,
        total: usize,
    ) {
        if let Some(job) = self.v.export.as_mut().filter(|j| j.id == id) {
            if !title.is_empty() {
                job.current = title.to_string();
            }
            job.done = done;
            job.total = total;
            ctx.request_repaint();
        }
    }

    pub fn export_done(&mut self, ctx: &mut Context, id: u64, outcome: worker::ExportOutcome) {
        if self.v.export.as_ref().is_some_and(|j| j.id == id) {
            self.v.export = None;
        }
        match outcome {
            worker::ExportOutcome::Done(summary) => {
                let msg = if summary.failed > 0 {
                    tf(
                        "Downloaded {saved} of {total} tracks",
                        &[
                            ("saved", &summary.saved.to_string()),
                            ("total", &(summary.saved + summary.failed).to_string()),
                        ],
                    )
                } else if summary.saved == 1 && !summary.last.is_empty() {
                    tf("Downloaded {name}", &[("name", &summary.last)])
                } else {
                    tf(
                        "Downloaded {count} tracks",
                        &[("count", &summary.saved.to_string())],
                    )
                };
                let icon = if summary.failed > 0 {
                    Icon::Warning
                } else {
                    Icon::Check
                };
                ctx.toast(Some(icon), &msg);
            }
            worker::ExportOutcome::Cancelled => {
                ctx.toast(Some(Icon::Info), tr("Download canceled"));
            }
            worker::ExportOutcome::Failed(message) => {
                ctx.toast(Some(Icon::Warning), &message);
            }
        }
        if let Some(next) = self.v.export_queue.first().cloned() {
            self.v.export_queue.remove(0);
            self.begin_export(ctx, next);
        }
        ctx.request_repaint();
    }

    /// Tracks of a loaded playlist, Liked Songs or album, for batch export.
    pub fn export_tracks_for(&self, uri: &str) -> Option<Vec<Track>> {
        let key = canonical_uri(uri);
        self.pages
            .values()
            .find_map(|p| match &**p {
                Page::List(l) if canonical_uri(&l.uri) == key => Some(l.tracks.clone()),
                Page::Album(a) if canonical_uri(&a.uri) == key => Some(a.tracks.clone()),
                _ => None,
            })
            .filter(|tracks| !tracks.is_empty())
    }

    pub fn is_downloaded(&self, uri: &str) -> bool {
        self.downloads.get(uri).is_some()
    }

    pub fn start_download(&mut self, ctx: &mut Context, uri: &str) {
        let uri = canonical_uri(uri);
        if !uri.starts_with("spotify:playlist:") && uri != LIKED {
            return;
        }
        if self.is_downloaded(&uri) {
            return;
        }
        if self.download.is_some() {
            ctx.toast(Some(Icon::Info), tr("A download is already in progress."));
            return;
        }
        let snapshot = match self.pages.get(&Route::item(&uri)).map(AsRef::as_ref) {
            Some(Page::List(l)) => Some(OfflinePlaylist::from(l)),
            _ => None,
        };
        let title = snapshot.as_ref().map(|p| p.title.clone()).unwrap_or_default();
        let total = snapshot.as_ref().map_or(0, |p| p.download_uris().len());
        let cancel = Arc::new(AtomicBool::new(false));
        self.download = Some(ActiveDownload {
            uri: uri.clone(),
            title: title.clone(),
            done: 0,
            total,
            canceling: false,
            cancel: cancel.clone(),
        });
        self.jobs
            .download_playlist(uri, snapshot, cancel, self.extra.download_quality);
        let msg = if title.is_empty() {
            tr("Downloading…").to_string()
        } else {
            tf("Downloading {name}", &[("name", &title)])
        };
        ctx.toast(Some(Icon::Download), &msg);
        ctx.request_repaint();
    }

    pub fn cancel_download(&mut self, ctx: &mut Context, uri: &str) {
        let uri = canonical_uri(uri);
        let Some(job) = self.download.as_mut().filter(|d| d.uri == uri) else {
            return;
        };
        if !job.canceling {
            job.canceling = true;
            job.cancel.store(true, Ordering::Relaxed);
            ctx.request_repaint();
        }
    }

    pub fn remove_download(&mut self, ctx: &mut Context, uri: &str) {
        if self.download.is_some() {
            ctx.toast(Some(Icon::Info), tr("A download is already in progress."));
            return;
        }
        let cache = AudioCache::default_dir();
        let uri = canonical_uri(uri);
        if self
            .downloads
            .remove_playlist_and_unpin(&uri, &cache)
            .is_some()
        {
            let _ = self.downloads.save_default();
            ctx.toast(Some(Icon::Trash), tr("Download removed"));
            ctx.request_repaint();
        }
    }

    pub fn download_progress(
        &mut self,
        ctx: &mut Context,
        uri: &str,
        title: &str,
        done: usize,
        total: usize,
    ) {
        if let Some(job) = self.download.as_mut().filter(|d| d.uri == uri) {
            if !title.is_empty() {
                job.title = title.to_string();
            }
            job.done = done;
            job.total = total;
            ctx.request_repaint();
        }
    }

    pub fn download_done(&mut self, ctx: &mut Context, uri: &str, outcome: DownloadOutcome) {
        if self.download.as_ref().is_some_and(|d| d.uri == uri) {
            self.download = None;
        }
        match outcome {
            DownloadOutcome::Done(playlist) => {
                let name = if playlist.title.is_empty() {
                    playlist.uri.clone()
                } else {
                    playlist.title.clone()
                };
                let mut next = self.downloads.clone();
                next.insert(*playlist);
                match next.save_default() {
                    Ok(()) => {
                        self.downloads = next;
                        let msg = tf("Downloaded {name}", &[("name", &name)]);
                        ctx.toast(Some(Icon::Check), &msg);
                    }
                    Err(_) => {
                        let cache = AudioCache::default_dir();
                        OfflineManifest::cleanup_unsaved(&OfflineManifest::default_path(), &cache);
                        ctx.toast(Some(Icon::Warning), tr("Couldn't save the download."));
                    }
                }
            }
            DownloadOutcome::Cancelled => {
                ctx.toast(Some(Icon::Info), tr("Download canceled"));
            }
            DownloadOutcome::Failed(message) => {
                ctx.toast(Some(Icon::Warning), &message);
            }
        }
        ctx.request_repaint();
    }

    /// Status at the top of the open library while a download runs. Returns how far
    /// the rest of the panel moves down for it.
    pub fn spotify_download_header(&mut self, ui: &mut Ui, a: Rect) -> f32 {
        let active = self.download.is_some() || self.v.export.is_some();
        let show = ui
            .ctx
            .animate_bool(Id::new("library-download"), active, Tuning::SMOOTH)
            .clamp(0., 1.);
        if show < 0.001 {
            return 0.;
        }
        let shift = DOWNLOAD_HEADER * show;
        let Some((done, total, canceling)) = self
            .v
            .export
            .as_ref()
            .map(|e| (e.done, e.total, e.canceling))
            .or_else(|| self.download.as_ref().map(|d| (d.done, d.total, d.canceling)))
        else {
            return shift;
        };
        let target = if total > 0 {
            (done as f32 / total as f32).clamp(0., 1.)
        } else {
            0.
        };
        let bar = ui.ctx.animate(Id::new("library-download-bar"), target, Tuning::SMOOTH).clamp(0., 1.);
        ui.ctx.request_repaint_after(Duration::from_millis(33));
        let title = tr("Downloading");
        let count = if total > 0 {
            tf("{done} of {total}", &[("done", &done.to_string()), ("total", &total.to_string())])
        } else {
            String::new()
        };
        let clip = rect(a.left(), a.top(), a.width(), shift);
        let opacity = ui.opacity;
        ui.in_rect("download-status", clip, |ui| {
            ui.clip = ui.clip.intersect(clip);
            ui.opacity = opacity * show;
            let inner = rect(a.left() + 16., a.top() + 12., a.width() - 32., 26.);
            text(ui, inner, title, 14., Weight::Bold, WHITE);
            if !count.is_empty() {
                right(ui, inner, &count, 13., Weight::Semibold, WHITE);
            }
            let track = rect(inner.left(), a.top() + 38., inner.width(), 4.);
            ui.painter().fill(track, Corner::Capsule, Color::white(0.11));
            let w = track.width() * bar;
            if w > 0.5 {
                let fill = rect(track.left(), track.top(), w.max(4.), track.height());
                let base_c = if css::spotify() { accent_color() } else { SPOTIFY_GREEN };
                ui.painter().fill(fill, Corner::Capsule, base_c.fade(if canceling { 0.45 } else { 1. }));
            }
        });
        shift
    }

    /// Compact ring above the covers of the folded rail while a download runs.
    /// Returns how far the covers move down for it.
    pub fn spotify_rail_download(&mut self, ui: &mut Ui, a: Rect) -> f32 {
        let show = ui
            .ctx
            .animate_bool(
                Id::new("library-download"),
                self.download.is_some() || self.v.export.is_some(),
                Tuning::SMOOTH,
            )
            .clamp(0., 1.);
        if show < 0.001 {
            return 0.;
        }
        let shift = 34. * show;
        let Some((uri, done, total, canceling)) = self
            .v
            .export
            .as_ref()
            .map(|e| (String::new(), e.done, e.total, e.canceling))
            .or_else(|| {
                self.download
                    .as_ref()
                    .map(|d| (d.uri.clone(), d.done, d.total, d.canceling))
            })
        else {
            return shift;
        };
        let (label, tip) = (DownloadButton::Active { done, total, canceling }).labels();
        let b = sub(a, a.width() * 0.5 - 16., 56., 32., 32.);
        let id = ui.make_id("rail-download");
        let r = ui.interact(id, b, Sense::Click);
        if r.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Pointer
        }
        ui.ctx.focusable(id);
        if let Some(n) = ui.access(id, rust_glass::accessibility::Role::Button, b) {
            n.label(&label);
        }
        let h = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
        let d = press(ui, &r);
        ui.focus_ring(id, b, 12.);
        if r.hovered {
            tooltip(ui.ctx, r.id, r.rect, &tip);
        }
        let progress = if total > 0 {
            ui.ctx
                .animate(id.with("progress"), (done as f32 / total as f32).clamp(0., 1.), Tuning::SMOOTH)
                .clamp(0., 1.)
        } else {
            0.
        };
        ui.ctx.request_repaint_after(Duration::from_millis(33));
        let spin = ui.ctx.time as f32 * 2.4;
        let ink = text_color();
        let opacity = ui.opacity;
        ui.opacity = opacity * show;
        let mid = b.center();
        let scale = 1. + 0.04 * h - 0.08 * d;
        let mut p = ui.painter();
        download_ring(&mut p, mid, 13. * scale, 2.6, progress, total, spin, canceling);
        p.fill(
            Rect::from_center_size(mid, Vec2::splat(5.6 * scale)),
            1.3,
            ink.fade(if canceling { 0.65 } else { 1. }),
        );
        drop(p);
        ui.opacity = opacity;
        if r.clicked() {
            if uri.is_empty() {
                self.cancel_export(ui.ctx);
            } else {
                self.cancel_download(ui.ctx, &uri);
            }
        }
        shift
    }
}
