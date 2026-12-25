//! Spotify skin: the docked and expanded transition editor share one draft.
mod actions;
mod controls;
mod waves;

use super::*;
use crate::mixer::{self, Audition, CurveDrag, CurveKind, Editor, MixAction};
use rust_glass::context::Cursor;
use rust_glass::geometry::lerp;
use rustify_core::mix::{
    bar_options, beatmatchable, Beatmatch, FxStyle, LoopStyle, Preset, Song, Transition,
};
use rustify_player::{Blend, Curve, EqBlend, FilterBlend, VolumeBlend};
use std::hash::Hash;

const CARD_BG: u32 = 0x1f1f1f;
const GREEN: u32 = 0x1ed760;
const CYAN: u32 = 0x39b8e8;
const YELLOW: u32 = 0xf8c828;
const PURPLE: u32 = 0xef97ff;

fn green_button(ui: &mut Ui, key: impl Hash, a: Rect, label: &str, enabled: bool) -> bool {
    let (r, h) = hit(ui, key, a, label);
    let b = if enabled {
        a.shrink(press(ui, &r) - h)
    } else {
        a
    };
    let bg = if enabled {
        Color::hex(GREEN).lerp(Color::hex(0x3be478), h)
    } else {
        Color::hex(0x174c2c)
    };
    ui.painter().fill(b, Corner::Capsule, bg);
    center(ui, b, label, 14., Weight::Bold, Color::BLACK);
    if r.hovered && !enabled {
        ui.ctx.cursor = Cursor::NotAllowed;
    }
    enabled && r.clicked()
}

fn tool(ui: &mut Ui, key: impl Hash, a: Rect, i: Icon, label: &str, enabled: bool) -> bool {
    if !enabled {
        ui.painter().icon(a.center(), 18., i, Color::white(0.22));
        return false;
    }
    let (r, h) = hit(ui, key, a, label);
    ui.painter().fill(a, Corner::Capsule, Color::white(0.1 * h));
    ui.painter().icon(a.center(), 18., i, MUTED.lerp(WHITE, h));
    if r.hovered {
        tooltip(ui.ctx, r.id, a, label);
    }
    r.clicked()
}

impl Desk {
    pub fn mix_panel_motion(&mut self, ctx: &mut Context) -> (f32, f32) {
        if self
            .mixer
            .editor
            .as_ref()
            .is_some_and(|e| e.closing.is_none() && !self.mixes(&e.list))
        {
            self.player.send(PlayerCommand::StopMixPreview);
            if let Some(e) = self.mixer.editor.as_mut() {
                e.closing = Some(ctx.time);
                e.audition = None;
            }
        }
        let editor = self.mixer.editor.as_ref().filter(|e| e.closing.is_none());
        let open = editor.is_some();
        let expanded = editor.is_some_and(|e| e.expanded);
        let t = ctx
            .animate_bool(Id::new("mix-panel-vis"), open, Tuning::new(0.24, 1.))
            .clamp(0., 1.);
        let full = ctx
            .animate_bool(Id::new("mix-panel-full"), expanded, Tuning::new(0.26, 1.))
            .clamp(0., 1.);
        let (t, full) = if self.extra.reduce {
            (u8::from(open) as f32, u8::from(expanded) as f32)
        } else {
            (t, full)
        };
        if !open && t <= 0.001 {
            self.mixer.editor = None;
        }
        (t, full)
    }

    fn mix_track_row(&mut self, ui: &mut Ui, a: Rect, song: &Track, warn: bool) {
        let cy = a.center().y;
        self.cover(
            ui,
            Rect::from_center_size(vec2(a.left() + 12., cy), Vec2::splat(24.)),
            &song.art,
            false,
            Icon::Music,
        );
        let mut right = a.right();
        if let Some(tempo) = self.tempo(&song.uri) {
            if !tempo.key.is_empty() {
                let w = ui.ctx.measure(&tempo.key, 11., Weight::Bold).x + 10.;
                mixer::key_chip(ui, rect(right - w, cy - 9., w, 18.), tempo);
                right -= w + 6.;
            }
            let bpm = format!("{:.0} BPM", tempo.bpm);
            let l = ui.layout_text(&bpm, &TextStyle::new(13.));
            let c = if warn { Color::hex(0xffa42b) } else { MUTED };
            right -= l.size.x;
            ui.painter().text(vec2(right, cy - l.size.y * 0.5), &l, c);
            if warn {
                ui.painter()
                    .icon(vec2(right - 9., cy), 14., Icon::WarningCircle, c);
                right -= 17.;
            }
        }
        let x = a.left() + 34.;
        let w = (right - x - 8.).max(1.);
        let title = if song.title.is_empty() {
            tr("Untitled")
        } else {
            &song.title
        };
        let l = clamp(ui, title, 13.5, Weight::Bold, w, 1);
        ui.painter().text(vec2(x, cy - l.size.y * 0.5), &l, WHITE);
        let artists = i18n::label(&song.artist_names);
        if !artists.is_empty() && w - l.size.x > 16. {
            text(
                ui,
                rect(x + l.size.x, a.top(), w - l.size.x, a.height()),
                &format!(" · {artists}"),
                13.,
                Weight::Regular,
                MUTED,
            );
        }
    }

    fn mix_header(
        &mut self,
        ui: &mut Ui,
        a: Rect,
        e: &mut Editor,
        wide: bool,
    ) -> Option<MixAction> {
        let mut right = a.right();
        let mut slot = |w: f32| {
            right -= w + 5.;
            rect(right + 5., a.center().y - 16., w, 32.)
        };
        let mut action = None;
        if tool(ui, "mix-close", slot(32.), Icon::Close, tr("Close"), true) {
            action = Some(MixAction::Close);
        }
        let (glyph, name) = if e.expanded {
            (Icon::ArrowsIn, "Exit fullscreen")
        } else {
            (Icon::ArrowsOut, "Expand to fullscreen")
        };
        if tool(ui, "mix-expand", slot(32.), glyph, tr(name), true) {
            e.expanded = !e.expanded;
            e.reveal_preset = true;
            ui.ctx.request_repaint();
        }
        let w = (ui.ctx.measure(tr("Save"), 14., Weight::Bold).x + 24.).max(64.);
        if green_button(
            ui,
            "mix-save",
            slot(w),
            tr("Save"),
            e.saved != e.draft && !e.is_dragging(),
        ) {
            self.commit_mix_draft(e);
        }
        if wide {
            if tool(
                ui,
                "mix-redo",
                slot(32.),
                Icon::Redo,
                tr("Redo"),
                !e.redo.is_empty(),
            ) {
                e.history(true);
            }
            if tool(
                ui,
                "mix-undo",
                slot(32.),
                Icon::Undo,
                tr("Undo"),
                !e.undo.is_empty(),
            ) {
                e.history(false);
            }
        }
        let x = a.left();
        let title = tr("Edit transition");
        let room = (right - x - 8.).max(1.);
        let l = clamp(ui, title, 16., Weight::Bold, room, 1);
        let r = rect(x, a.top(), l.size.x, a.height());
        ui.painter()
            .text(vec2(x, r.center().y - l.size.y * 0.5), &l, WHITE);
        if hit(ui, "mix-list", r, title).0.clicked() {
            e.expanded = false;
            self.go(Route::item(&e.list));
        }
        if room >= l.size.x + 46. {
            let badge = rect(r.right() + 8., r.center().y - 8., 36., 16.);
            ui.painter().fill(badge, 4., Color::hex(GREEN));
            center(ui, badge, tr("Beta"), 11., Weight::Bold, Color::BLACK);
        }
        action
    }

    fn mix_bars(&self, songs: &[Track; 2]) -> Vec<u8> {
        let [a, b] = songs.each_ref().map(|t| Song {
            duration_ms: t.duration_ms,
            bpm: self.tempo(&t.uri).map_or(0., |t| t.bpm),
            grid: self.mixer.grids.get(&t.uri).and_then(Option::as_deref),
        });
        if beatmatchable(&a, &b).is_some() {
            bar_options(&a, &b).collect()
        } else {
            Vec::new()
        }
    }

    fn playing_transition(&self, e: &Editor) -> Option<f32> {
        let local = &self.local;
        let (from, blend) = local.mixing_from.as_ref()?;
        if e.list != local.context_uri
            || e.songs[0].uri != *from
            || e.songs[1].uri != local.now_playing.as_ref()?.uri
        {
            return None;
        }
        let elapsed = local.position_ms.saturating_sub(blend.enter_ms) as f32;
        Some((elapsed / (blend.length_ms as f32 * blend.speed)).clamp(0., 1.))
    }

    fn drive_preview(&mut self, ctx: &mut Context, e: &mut Editor) {
        let playing = self.playing_transition(e).is_some();
        if self.local.mix_preview.is_some() || playing {
            ctx.request_repaint_after(Duration::from_millis(25));
        }
        if let Some(pending) = &e.pending {
            if ctx.time >= pending.deadline {
                let pending = e.pending.take().expect("just checked");
                if e.closing.is_none() && self.remote_target().is_none() {
                    e.audition = Some(pending.request);
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(25));
            }
        }
        let Some(request) = e.audition.take() else {
            return;
        };
        if e.closing.is_some() || self.remote_target().is_some() {
            self.player.send(PlayerCommand::StopMixPreview);
            return;
        }
        if request == Audition::Edit {
            self.send_mix_edit(e, true);
            ctx.request_repaint();
            return;
        }
        if request == Audition::Open && self.local.is_playing() && playing {
            return;
        }
        let waiting = e.songs.iter().any(|t| {
            t.uri.starts_with("spotify:track:")
                && (self.tempo(&t.uri).is_none()
                    || !self.mixer.grids.get(&t.uri).is_some_and(Option::is_some))
        });
        if waiting && self.mixer.retry.is_none() && ctx.time < e.opened + 2. {
            e.audition = Some(request);
            ctx.request_repaint_after(Duration::from_millis(40));
            return;
        }
        if let Some(b) = self.planned(e.songs.each_ref(), e.draft.as_ref()) {
            if request == Audition::Open
                && self.local.is_playing()
                && self.local.context_uri == e.list
                && self
                    .local
                    .now_playing
                    .as_ref()
                    .is_some_and(|t| t.uri == e.songs[0].uri)
                && self
                    .local
                    .upcoming
                    .first()
                    .is_some_and(|t| t.track.uri == e.songs[1].uri)
                && self.local.position_ms.abs_diff(b.leave_ms) < 3000
            {
                return;
            }
            self.listen_pair(&e.songs, b);
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    pub(crate) fn spotify_mix_editor(&mut self, ui: &mut Ui) {
        let Some(mut e) = self.mixer.editor.take() else {
            return;
        };
        let full = ui.available();
        if full.width() < 260. || full.height() < 120. {
            self.mixer.editor = Some(e);
            return;
        }
        ui.enabled &= e.closing.is_none() && self.mixer.confirm.is_none();
        let wide = full.width() >= 620.;
        let compact = full.height() < 760.;
        let content = full.shrink2(vec2(16., 0.));
        let head = sub(
            content,
            0.,
            0.,
            content.width(),
            if compact { 52. } else { 64. },
        );
        let action = self.mix_header(ui, head, &mut e, wide);
        let body = Rect {
            min: vec2(content.left(), head.bottom()),
            max: content.max,
        };
        let songs = e.songs.clone();
        let blend = self.planned(songs.each_ref(), e.draft.as_ref());
        let visual = blend.or_else(|| self.planned(songs.each_ref(), None));
        let bars = self.mix_bars(&songs);
        let effects = self.extra.mix_effects;
        ui.in_rect(("mix-body", e.opened.to_bits()), body, |ui| {
            ScrollArea::new()
                .id("mix-scroll")
                .height(body.height())
                .bar_inset(1.)
                .show(ui, |ui| {
                    ui.spacing = 0.;
                    let (h, gap, label, divider, preset, space) = if compact {
                        (38., 5., 32., 28., 34., 8.)
                    } else {
                        (51., 8., 48., 52., 40., 16.)
                    };
                    let map = if wide {
                        if compact {
                            56.
                        } else {
                            84.
                        }
                    } else {
                        0.
                    };
                    let rows = if wide {
                        2.
                    } else if effects {
                        6.
                    } else {
                        4.
                    };
                    let promo = (!effects).then(|| controls::Promo::new(ui, wide, compact));
                    let fixed = map + 2. * label + divider + preset + 2. * space + rows * (h + gap)
                        - gap
                        + promo.as_ref().map_or(0., |p| p.height + space);
                    let height = (body.height() - fixed).clamp(
                        if compact { 128. } else { 178. },
                        if wide { 600. } else { 460. },
                    );
                    if wide {
                        let a = row(ui, map);
                        if let Some(b) = visual {
                            self.mix_minimap(
                                ui,
                                a.shrink2(vec2(0., 2.)),
                                &mut e,
                                &songs,
                                &b,
                                blend.is_some(),
                            );
                        }
                    }
                    let a = row(ui, label);
                    self.mix_track_row(ui, a, &songs[0], bars.is_empty());
                    let a = row(ui, height);
                    if let Some(b) = visual {
                        self.mix_waveform(ui, a, &mut e, &songs, &b, &bars, blend.is_some());
                    } else {
                        text(
                            ui,
                            a,
                            tr("These songs are too short to mix"),
                            14.,
                            Weight::Medium,
                            MUTED,
                        );
                    }
                    let a = row(ui, label);
                    self.mix_track_row(ui, a, &songs[1], bars.is_empty());
                    let a = row(ui, divider);
                    let w =
                        (a.width() - ui.ctx.measure(tr("Presets"), 11., Weight::Medium).x - 24.)
                            * 0.5;
                    for x in [a.left(), a.right() - w] {
                        ui.painter()
                            .fill(rect(x, a.center().y, w, 1.), 0., Color::white(0.14));
                    }
                    center(ui, a, tr("Presets"), 11., Weight::Medium, faint_color());
                    let a = row(ui, preset);
                    self.mix_presets(ui, a, &mut e, visual);
                    ui.space(space);
                    self.mix_controls(ui, &mut e, blend, !bars.is_empty(), wide, effects, h, gap);
                    if let Some(promo) = promo {
                        ui.space(space);
                        if promo.show(ui) {
                            self.extra.mix_effects = true;
                            self.save();
                        }
                    }
                    ui.space(space);
                });
        });
        // A resize or losing focus can remove the dragged widget before pointer-up.
        if !ui.ctx.input.down {
            e.end_drag(ui.ctx.time);
        }
        self.drive_preview(ui.ctx, &mut e);
        self.mixer.editor = Some(e);
        if let Some(action) = action {
            self.request_mix_action(action, ui.ctx);
            ui.ctx.request_repaint();
        }
    }
}
