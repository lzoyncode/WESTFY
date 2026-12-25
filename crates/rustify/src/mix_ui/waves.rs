use super::*;
use rust_glass::{accessibility::Role, input::Modifiers};
use rustify_core::mix::{Grid, Transition};

/// Each colour is a combination of low, mid and high bands. Draw only the
/// exposed part of each band so the dimmed tail keeps the same colour balance.
fn waveform(
    ui: &mut Ui,
    area: Rect,
    grid: &Grid,
    duration: u64,
    mirrored: bool,
    at: impl Fn(f32) -> (f32, f32),
) {
    let wave = &grid.wave;
    if wave.is_empty() || duration == 0 {
        return;
    }
    let colors = [
        0, 0x1737b1, 0xc98335, 0x844b1f, 0xf0e6d2, 0xedffff, 0xffedd0, 0xf3e6d0,
    ]
    .map(Color::hex);
    let step = (1. / ui.ctx.pixels_per_point).max(0.75);
    let count = (area.width() / step).ceil() as usize;
    let cy = if mirrored {
        area.center().y
    } else {
        area.bottom()
    };
    let scale = area.height() / 255. * if mirrored { 0.5 } else { 0.8 };
    let mut p = ui.painter();
    for i in 0..count {
        let x = area.left() + i as f32 * step;
        let (ms, opacity) = at(x);
        if !(0. ..duration as f32).contains(&ms) {
            continue;
        }
        let sample = (ms * wave.len() as f32 / duration as f32 - 0.5).max(0.);
        let index = (sample as usize).min(wave.len() - 1);
        let next = (index + 1).min(wave.len() - 1);
        let mut bands = [0, 1, 2].map(|n| {
            let level = lerp(wave[index][n] as f32, wave[next][n] as f32, sample.fract());
            (level * scale, 1usize << n)
        });
        bands.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut mask = 7;
        let mut last = 0.;
        for (height, band) in bands {
            let dy = height - last;
            if dy > 0. {
                let c = colors[mask].fade(opacity);
                if mirrored && last == 0. {
                    p.fill(rect(x, cy - height, step, dy * 2.), 0., c);
                } else {
                    p.fill(rect(x, cy - height, step, dy), 0., c);
                    if mirrored {
                        p.fill(rect(x, cy + last, step, dy), 0., c);
                    }
                }
            }
            mask ^= band;
            last = height;
        }
    }
}

fn key_position(
    key: Key,
    mods: Modifiers,
    pos: u64,
    end: u64,
    beats: &[(u32, bool)],
) -> Option<u64> {
    let forward = match key {
        Key::Home => return Some(0),
        Key::End => return Some(end),
        Key::Right | Key::Up | Key::PageUp => true,
        Key::Left | Key::Down | Key::PageDown => false,
        _ => return None,
    };
    let page = matches!(key, Key::PageUp | Key::PageDown);
    let bar = page || mods.shift;
    let fine = mods.alt && !page;
    if !fine && !beats.is_empty() {
        let mut times = beats.iter().filter(|b| !bar || b.1).map(|b| u64::from(b.0));
        return Some(if forward {
            times.find(|&ms| ms > pos).unwrap_or(end).min(end)
        } else {
            times.rev().find(|&ms| ms < pos).unwrap_or(0)
        });
    }
    let delta = if fine {
        10
    } else if bar {
        10_000
    } else {
        1000
    };
    Some(if forward {
        pos.saturating_add(delta).min(end)
    } else {
        pos.saturating_sub(delta)
    })
}

fn curve_color(kind: CurveKind) -> u32 {
    match kind {
        CurveKind::Volume => CYAN,
        CurveKind::Eq => YELLOW,
        CurveKind::Filter => PURPLE,
    }
}

fn curve_override(b: &Blend, kind: CurveKind, incoming: bool) -> &Curve {
    match (kind, incoming) {
        (CurveKind::Volume, false) => &b.volume_out,
        (CurveKind::Volume, true) => &b.volume_in,
        (CurveKind::Eq, false) => &b.eq_out,
        (CurveKind::Eq, true) => &b.eq_in,
        (CurveKind::Filter, false) => &b.filter_out,
        (CurveKind::Filter, true) => &b.filter_in,
    }
}

fn set_curve(t: &mut Transition, kind: CurveKind, incoming: bool, curve: Option<Curve>) {
    match (kind, incoming) {
        (CurveKind::Volume, false) => t.volume_out_curve = curve,
        (CurveKind::Volume, true) => t.volume_in_curve = curve,
        (CurveKind::Eq, false) => t.eq_out_curve = curve,
        (CurveKind::Eq, true) => t.eq_in_curve = curve,
        (CurveKind::Filter, false) => t.filter_out_curve = curve,
        (CurveKind::Filter, true) => t.filter_in_curve = curve,
    }
}

fn reveal_curve(kind: CurveKind, b: &Blend, incoming: bool) -> f32 {
    let base = |x: f32| base_curve(kind, b, incoming, x).unwrap_or(0.);
    let curve = curve_override(b, kind, incoming);
    if curve.is_active() {
        curve.sample(0., base)
    } else {
        base(0.)
    }
}

fn base_curve(kind: CurveKind, b: &Blend, incoming: bool, u: f32) -> Option<f32> {
    let u = u.clamp(0., 1.);
    match kind {
        CurveKind::Volume => {
            let (leaves, enters) = b.volume.gains(u, 0.0025);
            let gain = if incoming { enters } else { leaves };
            Some(if b.volume == VolumeBlend::Smooth { gain * gain } else { gain })
        }
        CurveKind::Eq => b
            .eq
            .bass(u)
            .map(|swap| 0.5 * if incoming { swap } else { 1. - swap }),
        CurveKind::Filter => b.filter.cutoff(incoming, u),
    }
}

fn curve_visible(kind: CurveKind, b: &Blend, incoming: bool) -> bool {
    let _ = reveal_curve(kind, b, incoming);
    base_curve(kind, b, incoming, 0.).is_some()
}

fn curve_points(
    kind: CurveKind,
    b: &Blend,
    incoming: bool,
    inner: Rect,
    custom: Option<&Curve>,
) -> Option<Vec<Vec2>> {
    if !curve_visible(kind, b, incoming) {
        return None;
    }
    let base = |x: f32| base_curve(kind, b, incoming, x).unwrap_or(0.);
    let curve = custom.unwrap_or_else(|| curve_override(b, kind, incoming));
    let mut out = Vec::with_capacity(121);
    for i in 0..=120 {
        let u = i as f32 / 120.;
        let y = if curve.is_active() { curve.sample(u, base) } else { base(u) };
        out.push(vec2(
            inner.left() + u * inner.width(),
            inner.bottom() - y.clamp(0., 1.) * inner.height(),
        ));
    }
    Some(out)
}

fn draw_curve(ui: &mut Ui, points: &[Vec2], color: Color, width: f32) {
    let mut p = ui.painter();
    for pair in points.windows(2) {
        p.line(pair[0], pair[1], width, color);
    }
}

fn default_handles(kind: CurveKind, b: &Blend, incoming: bool) -> Curve {
    let base = |x: f32| base_curve(kind, b, incoming, x).unwrap_or(0.);
    let xs: &[f32] = match kind {
        CurveKind::Volume if incoming => &[0., 0.5, 1.],
        CurveKind::Volume => &[0., 1.],
        CurveKind::Eq => &[0., 0.25, 0.5, 0.75, 1.],
        CurveKind::Filter => &[0., 0.5, 1.],
    };
    Curve::from_points(&xs.iter().map(|&x| (x, base(x))).collect::<Vec<_>>())
}

fn handles_for(kind: CurveKind, b: &Blend, incoming: bool) -> Curve {
    let curve = curve_override(b, kind, incoming);
    if curve.is_active() {
        *curve
    } else {
        default_handles(kind, b, incoming)
    }
}

fn format_db(value: f32) -> String {
    if value <= 0.0001 {
        "-? dB".into()
    } else {
        let mut db = 20. * value.log10();
        if db.abs() < 0.05 {
            db = 0.;
        }
        format!("{db:.1} dB")
    }
}

fn filter_is_low(b: &Blend, incoming: bool) -> bool {
    use FilterBlend::*;
    if incoming {
        matches!(b.filter, LowPassIn | LowPassInLowPass | LowPassInHighPass)
    } else {
        matches!(b.filter, LowPass | LowPassInLowPass | HighPassInLowPass)
    }
}

fn format_curve_value(kind: CurveKind, b: &Blend, incoming: bool, value: f32) -> String {
    match kind {
        CurveKind::Volume => format_db(value),
        CurveKind::Eq => format_db((value * 2.).clamp(0., 1.)),
        CurveKind::Filter => {
            let low = filter_is_low(b, incoming);
            let cutoff = value.clamp(0., 1.);
            let hz = if low { 200. * 90f32.powf(cutoff) } else { 20. * 400f32.powf(cutoff) };
            let text = if hz < 1000. {
                format!("{hz:.0} Hz")
            } else {
                format!("{:.1} kHz", hz / 1000.)
            };
            format!("{} {text}", if low { "LP" } else { "HP" })
        }
    }
}

fn dist_to_path(p: Vec2, points: &[Vec2]) -> f32 {
    let mut best = f32::MAX;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let ab = b - a;
        let denom = ab.x * ab.x + ab.y * ab.y;
        let t = if denom <= 1e-6 {
            0.
        } else {
            (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / denom).clamp(0., 1.)
        };
        let q = a + ab * t;
        best = best.min((p - q).length());
    }
    best
}

/// Draws the part of a rounded rectangle outline up to `progress`, 0..1.
fn outline_progress(ui: &mut Ui, rect: Rect, radius: f32, progress: f32, width: f32, color: Color) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5).max(0.);
    let (l, t, rt, bt) = (rect.left() + r, rect.top() + r, rect.right() - r, rect.bottom() - r);
    let mut pts = Vec::new();
    let arc = |cx: f32, cy: f32, start: f32, pts: &mut Vec<Vec2>| {
        for i in 0..=8 {
            let a = start + i as f32 / 8. * std::f32::consts::FRAC_PI_2;
            pts.push(vec2(cx + a.cos() * r, cy + a.sin() * r));
        }
    };
    arc(rt, t, -std::f32::consts::FRAC_PI_2, &mut pts);
    arc(rt, bt, 0., &mut pts);
    arc(l, bt, std::f32::consts::FRAC_PI_2, &mut pts);
    arc(l, t, std::f32::consts::PI, &mut pts);
    pts.push(pts[0]);
    let total: f32 = pts.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    let mut left = total * progress.clamp(0., 1.);
    let mut p = ui.painter();
    for pair in pts.windows(2) {
        if left <= 0. {
            break;
        }
        let seg = pair[1] - pair[0];
        let len = seg.length();
        if len <= 1e-5 {
            continue;
        }
        let take = len.min(left);
        let end = pair[0] + seg * (take / len);
        p.line(pair[0], end, width, color);
        left -= take;
    }
}

fn positions(song: &Track, i: usize, b: &Blend) -> (u64, u64, u64, f32) {
    let (pos, speed) = if i == 0 {
        (b.leave_ms, 1.)
    } else {
        (b.enter_ms, b.speed)
    };
    let length = (b.length_ms as f64 * speed as f64).ceil() as u64;
    let end = song.duration_ms.saturating_sub(length);
    // Keep the middle 30 seconds out of both transition editors. On very
    // short songs, or for older saved edits, keep the current point reachable.
    let half = song.duration_ms / 2;
    let (min, max) = if half <= 15_000 + length {
        (0, end)
    } else if i == 0 {
        ((half + 15_000).min(pos), end)
    } else {
        (0, (half - 15_000 - length).max(pos))
    };
    (pos, min, max, speed)
}

fn snapped(target: u64, min: u64, max: u64, beats: &[(u32, bool)], bar: bool, b: &Blend) -> u64 {
    if b.bars == 0 || target <= min || target >= max {
        return target.clamp(min, max);
    }
    let split = beats.partition_point(|&(ms, _)| u64::from(ms) < target);
    let eligible = |beat: &&(u32, bool)| !bar || beat.1;
    let left = beats[..split].iter().rev().find(eligible);
    let right = beats[split..].iter().find(eligible);
    left.into_iter()
        .chain(right)
        .map(|&(ms, _)| u64::from(ms))
        .min_by_key(|ms| ms.abs_diff(target))
        .filter(|ms| (min..=max).contains(ms))
        .filter(|ms| bar || ms.abs_diff(target) <= b.length_ms / u64::from(b.bars) / 5)
        .unwrap_or(target)
}

impl Desk {
    fn move_wave(&self, e: &mut Editor, i: usize, b: &Blend, target: u64, now: f64, nudge: bool) {
        let (pos, min, end, _) = positions(&e.songs[i], i, b);
        let target = target.clamp(min, end);
        if pos == target {
            return;
        }
        let mut t = e.draft.unwrap_or_else(|| self.automatic(b));
        t.start_ms[i] = Some(target);
        t.preset = None;
        if e.dragging.is_some() {
            // Moving a control is silent: the new transition sounds once,
            // when the pointer is released.
            e.draft = Some(t);
            return;
        }
        let previous = e.nudge.filter(|&(lane, last, _)| i == lane && now - last < 1.5);
        if nudge && previous.is_some() {
            e.draft = Some(t);
            e.changed();
        } else {
            e.change(Some(t));
        }
        if nudge {
            e.nudge = Some((i, now, previous.map_or(pos, |(_, _, start)| start)));
        }
    }

    fn drag_wave(
        &self,
        ui: &mut Ui,
        e: &mut Editor,
        i: usize,
        b: &Blend,
        r: &Response,
        ms_per_px: f32,
        overview: bool,
    ) {
        let (pos, min, end, _) = positions(&e.songs[i], i, b);
        if r.hovered || r.held {
            ui.ctx.cursor = Cursor::Grab;
        }
        let origin = r.id.with("start");
        if r.pressed {
            ui.ctx.set_focus(Some(r.id));
            ui.ctx.set(origin, (pos, ms_per_px));
            e.nudge = None;
            e.audition = None;
            e.pending = None;
            e.curve_drag = None;
            e.hover_curve = None;
            self.player.send(PlayerCommand::HoldMixPreview);
            e.dragging = Some((i, e.draft));
        }
        if r.held || r.released {
            if let Some(p) = r.pointer {
                let (start, ms_per_px): (u64, f32) = ui.ctx.get(origin);
                let delta = (p.x - ui.ctx.input.press_origin.x) * ms_per_px;
                let mut target = (start as f32 - delta).round() as u64;
                let bar = overview || ui.ctx.input.modifiers.shift;
                if r.released && target != start {
                    if let Some(Some(grid)) = self.mixer.grids.get(&e.songs[i].uri) {
                        target = snapped(target, min, end, &grid.beats, bar, b);
                    }
                }
                if target == start {
                    if let Some((_, previous)) = e.dragging.filter(|(_, t)| *t != e.draft) {
                        e.draft = previous;
                    }
                } else {
                    self.move_wave(e, i, b, target, ui.ctx.time, false);
                    ui.ctx.request_repaint();
                }
            }
        }
    }

    pub(super) fn mix_minimap(
        &mut self,
        ui: &mut Ui,
        a: Rect,
        e: &mut Editor,
        songs: &[Track; 2],
        b: &Blend,
        enabled: bool,
    ) {
        ui.painter().fill(a, 4., Color::hex(CARD_BG));
        ui.painter().stroke(a, 4., 2., Color::hex(0x333333));
        let a = a.shrink(2.);
        let center = a.center().x;
        let duration = songs[0].duration_ms.max(songs[1].duration_ms);
        let px = a.width() / duration.max(1) as f32;
        for i in 0..2 {
            let song = &songs[i];
            let (pos, min, max, speed) = positions(song, i, b);
            let h = a.height() / 2.;
            let lane = sub(a, 0., i as f32 * h, a.width(), h).shrink2(vec2(0., 3.));
            let length = b.length_ms as f32 * speed;
            let x0 = center - length * px / 2.;
            let start = x0 - pos as f32 * px;
            let view = rect(x0, lane.top(), (length * px).max(2.), lane.height());
            ui.painter().fill(view, 4., Color::white(0.11));
            if let Some(grid) = self.grid(&song.uri) {
                waveform(ui, lane, &grid, song.duration_ms, false, |x| {
                    let ms = (x - start) / px;
                    let opacity = if ms < min as f32 || ms > max as f32 + length {
                        0.23
                    } else {
                        1.
                    };
                    (ms, opacity)
                });
            }
            if enabled {
                let r = ui.interact(ui.make_id(("map", i)), lane, Sense::Drag);
                self.drag_wave(ui, e, i, b, &r, 1. / px, true);
            }
        }
    }

    fn wave_input(
        &mut self,
        ui: &mut Ui,
        lane: Rect,
        e: &mut Editor,
        b: &Blend,
        card: Rect,
        i: usize,
        grid: Option<&Grid>,
        allow: bool,
    ) {
        if !allow {
            return;
        }
        let id = ui.make_id(("mix-lane", i));
        let r = ui.interact(id, lane, Sense::Drag);
        let (pos, min, end, speed) = positions(&e.songs[i], i, b);
        ui.ctx.focusable(id);
        ui.focus_ring(id, lane, 6.);
        if let Some(node) = ui.access(id, Role::Slider, lane) {
            node.label(&e.songs[i].title)
                .numeric(pos as f64, min as f64, end as f64, Some(10.));
        }
        self.drag_wave(
            ui,
            e,
            i,
            b,
            &r,
            b.length_ms as f32 * speed / card.width(),
            false,
        );
        if r.focused && !e.is_dragging() {
            let beats = grid
                .filter(|_| b.bars > 0)
                .map_or(&[][..], |g| g.beats.as_slice());
            let mut target = pos;
            ui.ctx.input.keys.retain(|&(key, mods)| {
                if let Some(next) = key_position(key, mods, target, end, beats) {
                    target = next;
                    false
                } else {
                    true
                }
            });
            self.move_wave(e, i, b, target, ui.ctx.time, true);
        }
        let nudged = e.nudge.filter(|&(n, at, _)| n == i && ui.ctx.time - at < 1.5);
        if let Some((_, at, start)) = nudged {
            let delta = pos as i64 - start as i64;
            let label = tf("{n} ms", &[("n", &format!("{delta:+}"))]);
            let width = ui.ctx.measure(&label, 12., Weight::Bold).x + 16.;
            let a = Rect::from_center_size(lane.center(), vec2(width, 24.));
            ui.painter().fill(a, 6., Color::black(0.78));
            center(ui, a, &label, 12., Weight::Bold, WHITE);
            ui.ctx.request_repaint_after(Duration::from_secs_f64(1.5 - (ui.ctx.time - at)));
        }
    }

    pub(super) fn mix_waveform(
        &mut self,
        ui: &mut Ui,
        a: Rect,
        e: &mut Editor,
        songs: &[Track; 2],
        b: &Blend,
        bars: &[u8],
        enabled: bool,
    ) {
        let frame = a.expand2(vec2(16., 0.));
        let card = frame.shrink2(vec2(if a.width() >= 588. { 120. } else { 48. }, 0.));
        let length = b.length_ms as f32;
        let px = card.width() / length;
        let margin = (a.height() * 0.085).clamp(10., 32.);
        let clip = ui.clip;
        ui.clip = clip.expand2(vec2(16., 0.)).intersect(frame);
        ui.painter().fill(card, 16., Color::hex(0x252525));

        let mut lanes = [Rect::default(); 2];
        let mut inners = [Rect::default(); 2];
        let grids = [self.grid(&songs[0].uri), self.grid(&songs[1].uri)];
        for i in 0..2 {
            let lane = sub(frame, 0., i as f32 * frame.height() / 2., frame.width(), frame.height() / 2.);
            let y = if i == 0 { lane.top() + margin } else { lane.top() + 21. };
            let inner = rect(card.left(), y, card.width(), (lane.height() - margin - 21.).max(1.));
            lanes[i] = lane;
            inners[i] = inner;
            let song = &songs[i];
            let (pos, _, _, speed) = positions(song, i, b);
            if let Some(grid) = grids[i].as_deref() {
                let area = rect(lane.left(), y, lane.width(), inner.height());
                waveform(ui, area, grid, song.duration_ms, true, |x| {
                    let mut delta = (x - card.left()) / px;
                    let faint = !enabled || (i == 0 && delta > length) || (i == 1 && delta < 0.);
                    if i == 0
                        && (0. ..length).contains(&delta)
                        && b.loop_ms > 0
                        && b.loop_ms < b.length_ms as u32
                    {
                        delta = b.loop_position(delta as u64, u64::from(b.loop_ms), b.length_ms) as f32;
                    }
                    (pos as f32 + delta * speed, if faint { 0.18 } else { 1. })
                });
                if b.bars > 0 && e.dragging.is_some() {
                    let y = if i == 0 { inner.bottom() } else { inner.top() };
                    for &(ms, bar) in &grid.beats {
                        let x = card.left() + (ms as f32 - pos as f32) * px / speed;
                        if x >= lane.left() && x <= lane.right() {
                            let dy = if bar { 12. } else { 6. };
                            let tip = if i == 0 { y - dy } else { y + dy };
                            ui.painter().line(vec2(x, y), vec2(x, tip), 1., Color::white(if bar { 0.7 } else { 0.35 }));
                        }
                    }
                }
            }
        }

        let show_bars = b.bars > 0 && !bars.is_empty();
        let btn = Rect::from_center_size(
            card.center() - vec2(if show_bars { 43. } else { 0. }, 0.),
            vec2(48., 32.),
        );
        let bar_area = rect(btn.right() + 6., btn.top(), 80., 32.);
        let over_controls = btn.expand(4.).contains(ui.ctx.pointer_or(vec2(-10000., -10000.)))
            || (show_bars && bar_area.expand(4.).contains(ui.ctx.pointer_or(vec2(-10000., -10000.))));

        let mut clicked_curve = false;
        let mut hovered_node: Option<(usize, usize)> = None;
        e.hover_curve = None;
        if enabled {
            let pointer = ui.ctx.pointer_or(vec2(-10000., -10000.));
            let in_card = card.expand(8.).contains(pointer);

            if let Some(drag) = &e.curve_drag {
                e.hover_curve = Some(drag.kind);
                hovered_node = Some((drag.lane, drag.index));
            } else if let Some(kind) = e.editing_curve {
                e.hover_curve = Some(kind);
                if !over_controls {
                    'nodes: for lane_i in 0..2 {
                        if !curve_visible(kind, b, lane_i == 1) {
                            continue;
                        }
                        let handles = handles_for(kind, b, lane_i == 1);
                        for (idx, p) in handles.points().iter().enumerate() {
                            let pos = vec2(
                                inners[lane_i].left() + p.position * inners[lane_i].width(),
                                inners[lane_i].bottom() - p.value * inners[lane_i].height(),
                            );
                            if (pointer - pos).length() <= 13. {
                                hovered_node = Some((lane_i, idx));
                                break 'nodes;
                            }
                        }
                    }
                }
            } else if e.dragging.is_none() && in_card && !over_controls {
                let mut best = 8.5f32;
                for lane_i in 0..2 {
                    for kind in [CurveKind::Filter, CurveKind::Eq, CurveKind::Volume] {
                        let Some(path) = curve_points(kind, b, lane_i == 1, inners[lane_i], None) else {
                            continue;
                        };
                        let d = dist_to_path(pointer, &path);
                        if d <= best {
                            best = d;
                            e.hover_curve = Some(kind);
                        }
                    }
                }
            }

            // Enter curve editing on a click on a curve line, and leave it on a click outside.
            if ui.ctx.input.pressed {
                if e.curve_drag.is_none() && e.dragging.is_none() {
                    if let Some(kind) = e.editing_curve {
                        if !in_card {
                            e.editing_curve = None;
                            e.hover_curve = None;
                            clicked_curve = true;
                        } else if let Some((lane_i, idx)) = hovered_node {
                            let handles = handles_for(kind, b, lane_i == 1);
                            let locked = kind == CurveKind::Volume
                                && (idx == 0 || idx + 1 == handles.points().len());
                            if !locked {
                                let p = handles.points()[idx];
                                let inner = inners[lane_i];
                                let at = vec2(
                                    inner.left() + p.position * inner.width(),
                                    inner.bottom() - p.value * inner.height(),
                                );
                                e.curve_drag = Some(CurveDrag {
                                    kind,
                                    lane: lane_i,
                                    index: idx,
                                    previous: e.draft,
                                    curve: handles,
                                    offset: pointer - at,
                                    moved: false,
                                });
                                clicked_curve = true;
                                ui.ctx.request_repaint();
                            }
                        } else if !over_controls {
                            // Clicking the curve itself inserts a key point there and starts dragging it.
                            let mut insert = None;
                            for lane_i in 0..2 {
                                if !curve_visible(kind, b, lane_i == 1) {
                                    continue;
                                }
                                let custom = curve_override(b, kind, lane_i == 1);
                                let Some(path) = curve_points(kind, b, lane_i == 1, inners[lane_i], custom.is_active().then_some(custom)) else {
                                    continue;
                                };
                                if dist_to_path(pointer, &path) > 10. {
                                    continue;
                                }
                                let handles = handles_for(kind, b, lane_i == 1);
                                if handles.points().len() >= 8 {
                                    continue;
                                }
                                let inner = inners[lane_i];
                                let u = ((pointer.x - inner.left()) / inner.width()).clamp(0., 1.);
                                if handles.points().iter().any(|p| (p.position - u).abs() < 0.025) {
                                    continue;
                                }
                                let base = |x: f32| base_curve(kind, b, lane_i == 1, x).unwrap_or(0.);
                                let value = if custom.is_active() { custom.sample(u, base) } else { base(u) };
                                let mut pts: Vec<(f32, f32)> = handles.points().iter().map(|p| (p.position, p.value)).collect();
                                pts.push((u, value));
                                pts.sort_by(|a, b| a.0.total_cmp(&b.0));
                                let idx = pts.iter().position(|p| (p.0 - u).abs() < 1e-6).unwrap_or(0);
                                insert = Some((lane_i, Curve::from_points(&pts), idx));
                                break;
                            }
                            if let Some((lane_i, curve, idx)) = insert {
                                e.audition = None;
                                e.pending = None;
                                self.player.send(PlayerCommand::HoldMixPreview);
                                let previous = e.draft;
                                let mut t = previous.unwrap_or_else(|| self.automatic(b));
                                set_curve(&mut t, kind, lane_i == 1, Some(curve));
                                t.preset = None;
                                e.draft = Some(t);
                                e.curve_drag = Some(CurveDrag {
                                    kind,
                                    lane: lane_i,
                                    index: idx,
                                    previous,
                                    curve,
                                    offset: Vec2::ZERO,
                                    moved: true,
                                });
                                clicked_curve = true;
                                ui.ctx.request_repaint();
                            }
                        }
                    } else if let Some(kind) = e.hover_curve {
                        if in_card && !over_controls {
                            e.editing_curve = Some(kind);
                            clicked_curve = true;
                            ui.ctx.request_repaint();
                        }
                    }
                }
            }

            // Drag a curve point locally; audio and store commit only on release.
            if let Some(mut drag) = e.curve_drag.take() {
                let pointer = ui.ctx.pointer_or(vec2(-10000., -10000.)) - drag.offset;
                if ui.ctx.input.down || ui.ctx.input.released {
                    let pts = drag.curve.points();
                    if let Some(old) = pts.get(drag.index).copied() {
                        let inner = inners[drag.lane];
                        let n = pts.len();
                        let endpoint = drag.index == 0 || drag.index + 1 == n;
                        let locked = drag.kind == CurveKind::Volume && endpoint;
                        if !locked {
                            let value = ((inner.bottom() - pointer.y) / inner.height()).clamp(0., 1.);
                            let position = if endpoint {
                                old.position
                            } else {
                                let left = pts[drag.index - 1].position;
                                let right = pts[drag.index + 1].position;
                                let raw = ((pointer.x - inner.left()) / inner.width()).clamp(0., 1.);
                                if right - left > 0.06 {
                                    raw.clamp(left + 0.03, right - 0.03)
                                } else {
                                    old.position
                                }
                            };
                            if (position - old.position).abs() > 1e-4 || (value - old.value).abs() > 1e-4 {
                                let first_move = !drag.moved;
                                let mut next: Vec<(f32, f32)> = pts.iter().map(|p| (p.position, p.value)).collect();
                                next[drag.index] = (position, value);
                                drag.curve = Curve::from_points(&next);
                                drag.moved = true;
                                if first_move {
                                    e.audition = None;
                                    e.pending = None;
                                    self.player.send(PlayerCommand::HoldMixPreview);
                                }
                                let mut t = e.draft.unwrap_or_else(|| self.automatic(b));
                                set_curve(&mut t, drag.kind, drag.lane == 1, Some(drag.curve));
                                t.preset = None;
                                e.draft = Some(t);
                                ui.ctx.request_repaint();
                            }
                        }
                    }
                }
                e.curve_drag = Some(drag);
            }
        }

        let active_kind = e
            .curve_drag
            .as_ref()
            .map(|d| d.kind)
            .or(e.editing_curve)
            .or(e.hover_curve);

        if enabled {
            for lane_i in 0..2 {
                let inner = inners[lane_i];
                let incoming = lane_i == 1;
                for kind in [CurveKind::Eq, CurveKind::Filter, CurveKind::Volume] {
                    let dragged = e
                        .curve_drag
                        .as_ref()
                        .filter(|d| d.kind == kind && d.lane == lane_i)
                        .map(|d| &d.curve);
                    let custom = dragged.or_else(|| {
                        let c = curve_override(b, kind, incoming);
                        c.is_active().then_some(c)
                    });
                    let Some(path) = curve_points(kind, b, incoming, inner, custom) else {
                        continue;
                    };
                    let dim = active_kind.is_some_and(|active| active != kind);
                    draw_curve(
                        ui,
                        &path,
                        Color::hex(curve_color(kind)).fade(if dim { 0.15 } else { 1. }),
                        if dim { 2.2 } else { 2.8 },
                    );
                    if e.editing_curve == Some(kind) || e.curve_drag.as_ref().is_some_and(|d| d.kind == kind) {
                        let handles = dragged.copied().unwrap_or_else(|| handles_for(kind, b, incoming));
                        let n = handles.points().len();
                        for (idx, p) in handles.points().iter().enumerate() {
                            let pos = vec2(
                                inner.left() + p.position * inner.width(),
                                inner.bottom() - p.value * inner.height(),
                            );
                            let active = e.curve_drag.as_ref().is_some_and(|d| d.kind == kind && d.lane == lane_i && d.index == idx)
                                || hovered_node == Some((lane_i, idx));
                            let locked = kind == CurveKind::Volume && (idx == 0 || idx + 1 == n);
                            let fill = if active {
                                Color::hex(curve_color(kind))
                            } else {
                                Color::hex(CARD_BG)
                            };
                            let stroke = if active {
                                Color::hex(curve_color(kind))
                            } else {
                                Color::hex(curve_color(kind)).fade(if locked { 0.35 } else { 0.5 })
                            };
                            let r = if active { 7.5 } else { 6.5 };
                            let circle = Rect::from_center_size(pos, Vec2::splat(r * 2.));
                            let mut pnt = ui.painter();
                            pnt.fill(circle, Corner::Capsule, fill);
                            pnt.stroke(circle, Corner::Capsule, 2., stroke);
                        }
                    }
                }
            }

            // Value badge while dragging a point.
            if let Some(drag) = &e.curve_drag {
                if let Some(point) = drag.curve.points().get(drag.index) {
                    let inner = inners[drag.lane];
                    let pos = vec2(
                        inner.left() + point.position * inner.width(),
                        inner.bottom() - point.value * inner.height(),
                    );
                    let text = format_curve_value(drag.kind, b, drag.lane == 1, point.value);
                    let w = ui.ctx.measure(&text, 12.5, Weight::Bold).x + 14.;
                    let badge = Rect::from_center_size(vec2(pos.x, pos.y - 26.), vec2(w.max(42.), 22.));
                    let badge = Rect {
                        min: vec2(badge.left().max(card.left() + 4.), badge.top().max(card.top() + 4.)),
                        max: vec2(badge.right().min(card.right() - 4.), badge.bottom().min(card.bottom() - 4.)),
                    };
                    ui.painter().fill(badge, 5., Color::hex(curve_color(drag.kind)));
                    center(ui, badge, &text, 12.5, Weight::Bold, Color::BLACK);
                }
            }

            if let Some((lane_i, idx)) = hovered_node {
                if let Some(kind) = e.editing_curve {
                    let handles = handles_for(kind, b, lane_i == 1);
                    if let Some(&p) = handles.points().get(idx) {
                        let pos = vec2(
                            inners[lane_i].left() + p.position * inners[lane_i].width(),
                            inners[lane_i].bottom() - p.value * inners[lane_i].height(),
                        );
                        let locked = kind == CurveKind::Volume && (idx == 0 || idx + 1 == handles.points().len());
                        if e.curve_drag.is_none() {
                            ui.ctx.cursor = if locked { Cursor::Pointer } else { Cursor::Grab };
                        }
                    }
                }
            } else if e.curve_drag.is_some() {
                ui.ctx.cursor = Cursor::Grab;
            } else if e.editing_curve.is_none() && e.hover_curve.is_some() {
                ui.ctx.cursor = Cursor::Pointer;
            }
        }

        if enabled {
            let progress = self.local.mix_preview.or_else(|| self.playing_transition(e));
            let x = card.left() + progress.unwrap_or_default().clamp(0., 1.) * card.width();
            ui.painter().line(vec2(x, card.top()), vec2(x, card.bottom()), 2., Color::hex(GREEN));

            let hide_preview = e.curve_drag.is_some()
                || e.dragging.is_some()
                || (e.hover_curve.is_some() && e.editing_curve.is_none());
            if !hide_preview {
                let active = self.local.mix_preview.is_some() || e.audition.is_some();
                let label = if active { "Stop transition preview" } else { "Play transition preview" };
                let (r, h) = hit(ui, "mix-preview", btn, tr(label));
                let d = press(ui, &r);
                ui.painter().fill(btn.shrink(d), 12., Color::hex(0x454545).lerp(Color::hex(0x616161), h));
                ui.painter().stroke(btn.shrink(d), 12., 1., Color::hex(0x525151));
                if active {
                    ui.painter().fill(Rect::from_center_size(btn.center(), Vec2::splat(12.)), 1., WHITE);
                } else {
                    ui.painter().icon(btn.center(), 15., Icon::Play, WHITE);
                }
                if let Some(pending) = &e.pending {
                    if pending.ring {
                        let frac = ((ui.ctx.time - pending.started) / (pending.deadline - pending.started).max(0.001)).clamp(0., 1.) as f32;
                        outline_progress(ui, btn.expand(1.), 13., frac, 2., Color::white(0.75));
                        ui.ctx.request_repaint_after(Duration::from_millis(25));
                    }
                }
                if r.clicked() {
                    if active {
                        e.audition = None;
                        e.pending = None;
                        self.player.send(PlayerCommand::StopMixPreview);
                    } else {
                        e.pending = None;
                        e.audition = Some(Audition::Listen);
                    }
                }
                if show_bars {
                    let (r, h) = hit(ui, "bars", bar_area, tr("Length in bars"));
                    ui.painter().fill(bar_area, 10., Color::hex(0x454545).lerp(Color::hex(0x616161), h));
                    let labels: Vec<_> = bars.iter().map(|n| tf("{n} bars", &[("n", &n.to_string())])).collect();
                    let selected = bars.iter().position(|&n| n == b.bars).unwrap_or(0);
                    center(ui, sub(bar_area, 0., 0., 64., 32.), &labels[selected], 12., Weight::Medium, WHITE);
                    ui.painter().icon(vec2(bar_area.right() - 12., bar_area.center().y), 14., Icon::ChevronDown, WHITE);
                    if r.clicked() {
                        ui.ctx.toggle_popup(r.id);
                    }
                    let labels: Vec<_> = labels.iter().map(String::as_str).collect();
                    if let Some(idx) = controls::select(ui, r.id, bar_area, &labels, selected) {
                        let mut t = e.draft.unwrap_or_else(|| self.automatic(b));
                        t.bars = bars[idx];
                        t.preset = None;
                        e.change(Some(t));
                    }
                }
            }
        }

        if enabled {
            let allow_wave = e.curve_drag.is_none()
                && e.editing_curve.is_none()
                && e.hover_curve.is_none()
                && e.dragging.is_none()
                && !clicked_curve;
            for lane_i in 0..2 {
                self.wave_input(
                    ui,
                    lanes[lane_i],
                    e,
                    b,
                    card,
                    lane_i,
                    grids[lane_i].as_deref(),
                    allow_wave,
                );
            }
        }
        ui.clip = clip;
    }
}

#[test]
fn drag_snaps_to_beats_and_overview_to_bars_only_with_beatmatching() {
    let grid = [(100, true), (600, false), (1100, false), (1600, false), (2100, true)];
    let mut b = Blend { length_ms: 4000, bars: 2, ..Default::default() };
    assert_eq!(snapped(552, 0, 2500, &grid, false, &b), 600);
    assert_eq!(snapped(552, 0, 2500, &grid, true, &b), 100);
    assert_eq!(snapped(1800, 0, 2000, &grid, true, &b), 1800);
    assert_eq!(snapped(190, 200, 2000, &grid, false, &b), 200);
    assert_eq!(snapped(2800, 0, 3000, &grid, false, &b), 2800);
    b.bars = 0;
    assert_eq!(snapped(552, 0, 2500, &grid, true, &b), 552);
}

#[test]
fn keyboard_follows_the_grid_or_uses_time() {
    let m = Modifiers::default();
    let grid = [
        (123, true),
        (647, false),
        (1100, false),
        (1599, false),
        (2098, true),
    ];
    let at = |key, mods, beats| key_position(key, mods, 647, 12_000, beats).unwrap();
    assert_eq!(at(Key::Left, m, &grid), 123);
    assert_eq!(at(Key::Up, m, &grid), 1100);
    assert_eq!(at(Key::Right, Modifiers { shift: true, ..m }, &grid), 2098);
    assert_eq!(at(Key::Down, Modifiers { alt: true, ..m }, &grid), 637);
    assert_eq!(at(Key::PageUp, m, &[]), 10_647);
    assert_eq!(at(Key::PageDown, m, &[]), 0);
    assert_eq!(at(Key::Right, m, &[]), 1647);
    assert_eq!(at(Key::Home, m, &grid), 0);
    assert_eq!(at(Key::End, m, &grid), 12_000);
}
