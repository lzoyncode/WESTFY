use super::*;
use rust_glass::text::TextLayout;
use std::rc::Rc;

pub(super) struct Promo {
    title: Rc<TextLayout>,
    body: Rc<TextLayout>,
    button: Vec2,
    wide: bool,
    pub(super) height: f32,
}

impl Promo {
    pub(super) fn new(ui: &mut Ui, wide: bool, compact: bool) -> Self {
        let button = vec2(
            ui.ctx.measure(tr("Try out"), 14., Weight::Bold).x + if wide { 64. } else { 32. },
            if wide { 48. } else { 32. },
        );
        let width = ui.available_width() - 32. - if wide { button.x + 16. } else { 0. };
        let style = |size| {
            TextStyle::new(size).wrap(width.max(80.)).align(if wide {
                TextAlign::Left
            } else {
                TextAlign::Center
            })
        };
        let title = ui.layout_text(
            tr("New effects are here"),
            &style(if compact { 14. } else { 16. }).weight(Weight::Bold),
        );
        let body = ui.layout_text(tr("Try new effects to take your transitions further. Things might change as we refine the experience and add functionality."), &style(if compact { 12. } else { 14. }));
        let height = (title.size.y
            + body.size.y
            + if wide {
                38.
            } else if compact {
                66.
            } else {
                86.
            })
        .max(80.);
        Self {
            title,
            body,
            button,
            wide,
            height,
        }
    }

    pub(super) fn show(self, ui: &mut Ui) -> bool {
        let a = row(ui, self.height);
        ui.painter().fill(a, 8., Color::hex(CARD_BG));
        let x = |l: &TextLayout| {
            if self.wide {
                a.left() + 16.
            } else {
                a.center().x - l.size.x / 2.
            }
        };
        let y = a.center().y
            - (self.title.size.y + self.body.size.y + if self.wide { 6. } else { 48. }) / 2.;
        let by = y + self.title.size.y + 6.;
        ui.painter()
            .text(vec2(x(&self.title), y), &self.title, WHITE);
        ui.painter()
            .text(vec2(x(&self.body), by), &self.body, MUTED);
        let pos = if self.wide {
            vec2(a.right() - self.button.x / 2. - 16., a.center().y)
        } else {
            vec2(a.center().x, by + self.body.size.y + 26.)
        };
        green_button(
            ui,
            "mix-try-out",
            Rect::from_center_size(pos, self.button),
            tr("Try out"),
            true,
        )
    }
}

pub(super) fn select(
    ui: &mut Ui,
    id: Id,
    anchor: Rect,
    options: &[&str],
    selected: usize,
) -> Option<usize> {
    let mut picked = None;
    let width = (anchor.width().clamp(170., 380.)).min(ui.ctx.screen.width() - 20.);
    let height = (options.len() as f32 * 38. - 2.).min(ui.ctx.screen.height() - 60.);
    popup(ui.ctx, id, anchor, width, |ui| {
        ScrollArea::new()
            .id("mix-choices")
            .height(height)
            .show(ui, |ui| {
                ui.spacing = 2.;
                for (i, label) in options.iter().enumerate() {
                    if ui
                        .add(MenuItem::new(label).checked(i == selected))
                        .clicked()
                    {
                        picked = Some(i);
                    }
                }
            });
    });
    if picked.is_some() {
        ui.ctx.set_popup(id, false);
    }
    picked
}

fn control<T: Copy + PartialEq>(
    ui: &mut Ui,
    a: Rect,
    name: &str,
    color: u32,
    values: &[T],
    labels: &[&str],
    value: &mut T,
    enabled: bool,
    kind: Option<CurveKind>,
    highlight: Option<CurveKind>,
    customised: bool,
) -> bool {
    let key = ("mix-style", name);
    let id = ui.make_id(key);
    let selected = values.iter().position(|v| v == value).unwrap_or(0);
    let hover = if enabled {
        let (r, h) = hit(ui, key, a, tr(name));
        if r.clicked() {
            ui.ctx.toggle_popup(id);
        }
        h
    } else {
        0.
    };
    let op = if enabled { 1. } else { 0.5 };
    ui.painter().fill(
        a,
        8.,
        Color::hex(CARD_BG)
            .lerp(Color::hex(0x2a2a2a), hover)
            .fade(op),
    );
    ui.painter().fill(
        rect(a.left() + 16., a.center().y - 7., 3., 14.),
        1.5,
        Color::hex(color).fade(op),
    );
    let label_w = ui
        .ctx
        .measure(tr(name), 14., Weight::Medium)
        .x
        .min(a.width() * 0.42)
        + 2.;
    text(
        ui,
        sub(a, 26., 0., label_w, a.height()),
        tr(name),
        14.,
        Weight::Medium,
        WHITE.fade(op),
    );
    let space = (a.width() - label_w - 66.).max(1.);
    let active = kind.is_some() && kind == highlight;
    let customise = active && !customised;
    let (shown, tint) = if customised {
        ("Custom", WHITE)
    } else if customise {
        ("Customise", Color::hex(GREEN))
    } else {
        (labels[selected], MUTED.lerp(WHITE, hover))
    };
    let l = clamp(ui, shown, 14., Weight::Regular, space, 1);
    let c = tint.fade(op);
    ui.painter().text(
        vec2(a.right() - 32. - l.size.x, a.center().y - l.size.y * 0.5),
        &l,
        c,
    );
    if !customise {
        ui.painter().icon(
            vec2(a.right() - 18., a.center().y),
            16.,
            Icon::ChevronDown,
            c,
        );
    }
    if enabled {
        if let Some(i) = select(ui, id, a, labels, selected) {
            *value = values[i];
            return true;
        }
    }
    false
}

fn beatmatching(ui: &mut Ui, a: Rect, on: bool, possible: bool, enabled: bool) -> bool {
    let name = tr("Beatmatching");
    let (r, h) = if enabled && possible {
        let (r, h) = hit(ui, "beatmatching", a, name);
        (r, h)
    } else {
        let r = ui.interact(ui.make_id("beatmatching"), a, Sense::Hover);
        if r.hovered && enabled {
            ui.ctx.cursor = Cursor::NotAllowed;
            tooltip(
                ui.ctx,
                r.id,
                a,
                tr("Beat matching not possible between these tracks"),
            );
        }
        (r, 0.)
    };
    ui.painter()
        .fill(a, 8., Color::hex(CARD_BG).lerp(Color::hex(0x2a2a2a), h));
    text(
        ui,
        sub(a, 16., 0., a.width() - 80., a.height()),
        name,
        14.,
        Weight::Medium,
        if enabled { WHITE } else { MUTED },
    );
    let active = possible && enabled;
    let t = ui
        .ctx
        .animate_bool(r.id.with("on"), active && on, Tuning::SNAP);
    let sw = Rect::from_center_size(vec2(a.right() - 37., a.center().y), vec2(42., 24.));
    let x = lerp(sw.left() + 12., sw.right() - 12., t);
    let opacity = if active { 1. } else { 0.4 };
    ui.painter().fill(
        sw,
        Corner::Capsule,
        Color::hex(0x535353)
            .lerp(Color::hex(GREEN), t)
            .fade(opacity),
    );
    ui.painter().fill(
        Rect::from_center_size(vec2(x, sw.center().y), Vec2::splat(20.)),
        Corner::Capsule,
        Color::white(opacity),
    );
    active && r.clicked()
}

impl Desk {
    pub(super) fn mix_controls(
        &self,
        ui: &mut Ui,
        e: &mut Editor,
        blend: Option<Blend>,
        possible: bool,
        wide: bool,
        effects: bool,
        h: f32,
        gap: f32,
    ) {
        let enabled = blend.is_some();
        let mut t = e
            .draft
            .unwrap_or_else(|| blend.map(|b| self.automatic(&b)).unwrap_or_default());
        let cols = if wide { 3 } else { 1 };
        let rows = if wide {
            2
        } else if effects {
            6
        } else {
            4
        };
        let area = row(ui, (h + gap) * rows as f32 - gap);
        let w = (area.width() + gap) / cols as f32 - gap;
        let cell = |i: usize| {
            sub(
                area,
                (i % cols) as f32 * (w + gap),
                (i / cols) as f32 * (h + gap),
                w,
                h,
            )
        };
        let volumes = [
            "Smooth crossfade",
            "Overlap",
            "Fade in fade out",
            "Cut in fade out",
            "Fade in cut out",
            "Center cut",
            "Crossfade",
            "Fade in fast out",
        ]
        .map(tr);
        let eq = [
            "Center bass swap",
            "End bass swap",
            "Start bass swap",
            "3-band fade",
            "Quick bass cut",
            "Long bass cut",
            "Start fade out",
            "Bass fade out",
            "None",
        ]
        .map(tr);
        let filters = [
            "Low pass filter out",
            "Low pass filter in",
            "Low pass filter in low pass filter out",
            "Low pass filter in high pass filter out",
            "High pass filter out",
            "High pass filter in",
            "High pass filter in high pass filter out",
            "High pass filter in low pass filter out",
            "High-pass filter half out",
            "Noise out end",
            "None",
        ]
        .map(tr);
        let active_curve = e.editing_curve.or(e.hover_curve);
        let (old_volume, old_eq, old_filter) = (t.volume, t.eq, t.filter);
        let mut changed = control(
            ui,
            cell(0),
            "Volume",
            CYAN,
            &VolumeBlend::ALL[..volumes.len()],
            &volumes,
            &mut t.volume,
            enabled,
            Some(CurveKind::Volume),
            active_curve,
            t.volume_out_curve.is_some() || t.volume_in_curve.is_some(),
        );
        changed |= control(
            ui,
            cell(1),
            "EQ",
            YELLOW,
            &EqBlend::MENU,
            &eq,
            &mut t.eq,
            enabled,
            Some(CurveKind::Eq),
            active_curve,
            t.eq_out_curve.is_some() || t.eq_in_curve.is_some(),
        );
        changed |= control(
            ui,
            cell(2),
            "Filter",
            PURPLE,
            &FilterBlend::MENU,
            &filters,
            &mut t.filter,
            enabled,
            Some(CurveKind::Filter),
            active_curve,
            t.filter_out_curve.is_some() || t.filter_in_curve.is_some(),
        );
        if t.volume != old_volume {
            t.volume_out_curve = None;
            t.volume_in_curve = None;
        }
        if t.eq != old_eq {
            t.eq_out_curve = None;
            t.eq_in_curve = None;
        }
        if t.filter != old_filter {
            t.filter_out_curve = None;
            t.filter_in_curve = None;
        }
        if effects {
            let fx = FxStyle::MENU.map(|v| tr(v.label()));
            let loops = LoopStyle::MENU.map(|v| tr(v.label()));
            changed |= control(
                ui,
                cell(3),
                "Effects",
                0xdadada,
                &FxStyle::MENU,
                &fx,
                &mut t.effect,
                enabled,
                None,
                None,
                false,
            );
            changed |= control(
                ui,
                cell(4),
                "Looping",
                0xffa500,
                &LoopStyle::MENU,
                &loops,
                &mut t.looping,
                enabled,
                None,
                None,
                false,
            );
        }
        let on = possible && t.beatmatch != Beatmatch::Off;
        if beatmatching(ui, cell(if effects { 5 } else { 3 }), on, possible, enabled) {
            t.beatmatch = if on { Beatmatch::Off } else { Beatmatch::On };
            changed = true;
        }
        if changed {
            t.preset = None;
            e.editing_curve = None;
            e.hover_curve = None;
            e.change(Some(t));
        }
    }

    pub(super) fn mix_presets(&self, ui: &mut Ui, a: Rect, e: &mut Editor, blend: Option<Blend>) {
        let shown = mixer::transition_name(e.draft.as_ref());
        let mut choices = Vec::with_capacity(12);
        if let Some(custom) = e.custom {
            choices.push(("Custom", Some(custom)));
        }
        choices.push(("Auto", None));
        let base = e
            .draft
            .filter(|t| t.preset != Some(Preset::NoTransition))
            .unwrap_or_else(|| blend.map(|b| self.automatic(&b)).unwrap_or_default());
        for p in Preset::ALL {
            let t = Transition {
                bars: base.bars,
                beatmatch: base.beatmatch,
                start_ms: base.start_ms,
                shift: base.shift,
                ..p.transition()
            };
            choices.push((p.label(), Some(t)));
        }
        let widths: Vec<_> = choices
            .iter()
            .map(|(key, _)| {
                ui.ctx.measure(tr(key), 14., Weight::Medium).x
                    + if *key == "Auto" { 44. } else { 24. }
            })
            .collect();
        let gap = 8.;
        let total = widths.iter().sum::<f32>() + (widths.len() - 1) as f32 * gap;
        let overflow = total > a.width();
        // Share the whole row. Reserve extra room only for longer translations.
        let mut available = a.width() - gap * (widths.len() - 1) as f32;
        let mut equal = available / widths.len() as f32;
        if !overflow {
            let mut sorted = widths.clone();
            sorted.sort_unstable_by(|a, b| b.total_cmp(a));
            for (i, &width) in sorted.iter().enumerate() {
                equal = available / (widths.len() - i) as f32;
                if width <= equal {
                    break;
                }
                available -= width;
            }
        }
        let view = a;
        let max = (total - view.width()).max(0.);
        if overflow {
            let wheel = ui.scroll_wheel(ui.make_id("preset-scroll"), a, true, true);
            e.preset_offset -= wheel.x + wheel.y;
            if e.reveal_preset {
                let i = choices
                    .iter()
                    .position(|(key, _)| *key == shown)
                    .unwrap_or(0);
                let left = widths[..i].iter().sum::<f32>() + i as f32 * gap;
                e.preset_offset = e
                    .preset_offset
                    .min(left)
                    .max(left + widths[i] - view.width());
            }
        }
        e.reveal_preset = false;
        e.preset_offset = e.preset_offset.clamp(0., max);
        let mut x = view.left() - e.preset_offset;
        let clip = ui.clip;
        ui.clip = clip.intersect(view);
        for ((key, draft), width) in choices.into_iter().zip(widths) {
            let w = if overflow { width } else { width.max(equal) };
            let b = rect(x, a.top(), w, a.height());
            x += w + gap;
            if !b.intersects(&ui.clip) {
                continue;
            }
            let (r, h) = hit(ui, ("mix-preset", key), b, tr(key));
            let active = shown == key;
            let bg = if active {
                WHITE
            } else {
                Color::hex(CARD_BG).lerp(Color::hex(0x303030), h)
            };
            let fg = if active { Color::BLACK } else { WHITE };
            let b = b.shrink(press(ui, &r) * 1.5);
            ui.painter().fill(b, 8., bg);
            let l = ui.layout_text(tr(key), &TextStyle::new(14.).weight(Weight::Medium));
            let mut start = b.center() - l.size * 0.5;
            if key == "Auto" {
                start.x += 9.;
                ui.painter()
                    .icon(vec2(start.x - 12., b.center().y), 14., Icon::Sparkles, fg);
            }
            ui.painter().text(start, &l, fg);
            if r.clicked() {
                e.editing_curve = None;
                e.hover_curve = None;
                e.change(draft);
            }
        }
        ui.clip = clip;
    }
}
