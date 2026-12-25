//! The choice between the two versions of the interface, on the first start and in Settings.
use super::*;

/// A version in a few strokes.
fn preview(ui: &mut Ui, a: Rect, skin: Skin, color: ThemeColor) {
    let k = a.width() / 100.;
    let at = |x: f32, y: f32, w: f32, h: f32| sub(a, x * k, y * k, w * k, h * k);
    let line = Color::white(0.32);
    let sw = color.swatch(skin);
    let mut p = ui.painter();
    match skin {
        Skin::Spotify => {
            let panel = Color::hex(0x121212).lerp(sw, if color == ThemeColor::Default { 0. } else { 0.08 });
            let bg = Color::hex(0x000000).lerp(sw, if color == ThemeColor::Default { 0. } else { 0.05 });
            p.fill(a, 6., bg);
            p.fill(at(40., 2.5, 26., 4.), Corner::Capsule, Color::hex(0x2a2a2a).lerp(sw, 0.1));
            p.fill(at(34., 2.5, 4., 4.), Corner::Capsule, Color::hex(0x2a2a2a).lerp(sw, 0.1));
            p.fill(at(2., 9., 20., 40.), 3., panel);
            p.fill(at(24., 9., 74., 40.), 3., panel);
            let header = if color == ThemeColor::Default { Color::hex(0x3f6db5) } else { sw.lerp(bg, 0.35) };
            p.gradient(at(24., 9., 74., 22.), 3., header, panel, vec2(0., 1.));
            p.fill(at(28., 13., 13., 13.), 2., Color::hex(0x8fb4e8).lerp(sw, 0.35));
            p.fill(at(44., 19., 30., 5.), 2., Color::WHITE);
            p.fill(at(28., 29., 5., 5.), Corner::Capsule, sw);
            for n in 0..3 {
                p.fill(at(28., 37. + n as f32 * 4., 40., 1.4), 1., line);
            }
            for n in 0..5 {
                p.fill(at(4., 12. + n as f32 * 7., 5., 5.), 1.5, Color::hex(0x3a3a3a).lerp(sw, 0.12));
                p.fill(at(11., 13.8 + n as f32 * 7., 8., 1.4), 1., line);
            }
            p.fill(at(36., 55.5, 28., 1.), 1., line);
            p.fill(at(48., 50.7, 3.6, 3.6), Corner::Capsule, sw);
            p.fill(at(3., 51., 6., 6.), 1.5, Color::hex(0x8fb4e8).lerp(sw, 0.35));
        }
        Skin::Glass => {
            let glass = Color::white(0.15);
            let (top, bottom) = if color == ThemeColor::Default {
                (Color::hex(0x6d55b8), Color::hex(0x1b1a3a))
            } else {
                (sw.lerp(Color::hex(0x141226), 0.38), sw.lerp(Color::hex(0x06050d), 0.84))
            };
            p.gradient(a, 6., top, bottom, vec2(0.4, 1.));
            p.fill(at(3., 4., 22., 51.), 5., glass);
            p.fill(at(30., 7., 13., 13.), 3., Color::hex(0xe7beff).lerp(sw, 0.45));
            p.fill(at(46., 9., 28., 4.), 2., Color::WHITE);
            for n in 0..5 {
                p.fill(at(30., 24. + n as f32 * 4.4, 50., 1.4), 1., line);
                p.fill(at(6., 9. + n as f32 * 8., 5., 5.), 1.5, Color::white(0.24));
                p.fill(at(13., 10.8 + n as f32 * 8., 9., 1.4), 1., line);
            }
            p.fill(at(34., 45., 58., 9.), Corner::Capsule, Color::white(0.24));
            p.fill(at(36., 46.5, 6., 6.), 2., Color::hex(0xe7beff).lerp(sw, 0.45));
            p.fill(at(60., 46.8, 5.4, 5.4), Corner::Capsule, Color::WHITE);
        }
    }
}
/// How tall [`cards`] are when they get `w`.
pub fn cards_height(w: f32) -> f32 {
    ((w - 16.) * 0.5 - 24.) * 0.6 + 102.
}
/// Both versions next to each other. Returns the one that was pressed.
pub fn cards(ui: &mut Ui, a: Rect, on: Option<Skin>) -> Option<Skin> {
    cards_with_colors(ui, a, on, ThemeColor::Default, ThemeColor::Default)
}
pub fn cards_with_colors(
    ui: &mut Ui,
    a: Rect,
    on: Option<Skin>,
    glass_color: ThemeColor,
    spotify_color: ThemeColor,
) -> Option<Skin> {
    let w = (a.width() - 16.) * 0.5;
    let mut picked = None;
    for (n, (skin, name)) in Skin::ALL.into_iter().enumerate() {
        let b = sub(a, n as f32 * (w + 16.), 0., w, a.height());
        let (r, h) = hit(ui, ("skin", n), b, name);
        let t = ui.ctx.animate_bool(r.id.with("on"), on == Some(skin), Tuning::SNAP);
        ui.painter().fill(b, 12., Color::white(0.06 + 0.05 * h));
        ui.painter().stroke(b, 12., 2., accent_color().fade(t.max(h * 0.5)));
        let pic = sub(b, 12., 12., w - 24., (w - 24.) * 0.6);
        let color = if skin == Skin::Spotify { spotify_color } else { glass_color };
        preview(ui, pic, skin, color);
        let what = match skin {
            Skin::Spotify => tr("Looks like the desktop app. Lightest on the GPU."),
            Skin::Glass => tr("Blurred glass over the artwork."),
        };
        text(ui, sub(b, 14., pic.height() + 20., w - 28., 24.), name, 16., Weight::Bold, WHITE);
        let l = clamp(ui, what, 13., Weight::Regular, w - 28., 2);
        ui.painter().text(vec2(b.left() + 14., pic.bottom() + 34.), &l, muted_color());
        if r.clicked() {
            picked = Some(skin)
        }
    }
    picked
}
/// Responsive 8-color palette picker for the active skin (Spotify or Liquid Glass).
pub fn color_picker(ui: &mut Ui, skin: Skin, current: ThemeColor) -> Option<ThemeColor> {
    let w = ui.available_width();
    let cols = if w < 440. { 2 } else { 4 };
    let rows = (ThemeColor::ALL.len() + cols - 1) / cols;
    let gap = 8.;
    let pill_h = 38.;
    let pad = 14.;
    let title_h = 26.;
    let total_h = pad + title_h + 6. + rows as f32 * pill_h + (rows.saturating_sub(1)) as f32 * gap + pad;
    let a = row(ui, total_h);
    ui.painter().fill(a, 13., Color::white(0.044));
    text(ui, sub(a, pad, pad - 2., w - pad * 2., title_h), tr("Theme color"), 15., Weight::Medium, WHITE);
    let inner_w = w - pad * 2.;
    let cell_w = (inner_w - gap * (cols - 1) as f32) / cols as f32;
    let mut picked = None;
    let start_y = pad + title_h + 6.;
    for (idx, (color, raw_label)) in ThemeColor::ALL.into_iter().enumerate() {
        let col = idx % cols;
        let r_idx = idx / cols;
        let b = sub(
            a,
            pad + col as f32 * (cell_w + gap),
            start_y + r_idx as f32 * (pill_h + gap),
            cell_w,
            pill_h,
        );
        let name = tr(raw_label);
        let (r, h) = hit(ui, ("theme-color", skin as u8, idx), b, name);
        let active = current == color;
        let t = ui.ctx.animate_bool(r.id.with("on"), active, Tuning::SNAP);
        let sw = color.swatch(skin);
        let mut p = ui.painter();
        p.fill(b, Corner::Capsule, sw.fade(0.16 * t).lerp(Color::white(0.07 + 0.06 * h), 1. - t));
        p.stroke(b, Corner::Capsule, if active { 1.8 } else { 1.0 }, sw.fade(t.max(h * 0.45)).lerp(Color::white(0.12), (1. - t) * (1. - h)));
        let dot = Rect::from_center_size(vec2(b.left() + 19., b.center().y), Vec2::splat(16.));
        if active {
            p.shadow(dot, Corner::Capsule, 6., sw.fade(0.5));
        }
        p.fill(dot, Corner::Capsule, sw);
        if active {
            p.fill(Rect::from_center_size(dot.center(), Vec2::splat(6.)), Corner::Capsule, Color::hex(0x0b0b12));
        }
        drop(p);
        text(ui, sub(b, 34., 0., (b.width() - 42.).max(0.), b.height()), name, 13.5, if active { Weight::Semibold } else { Weight::Medium }, if active { WHITE } else { MUTED });
        if r.clicked() {
            picked = Some(color);
        }
    }
    picked
}
/// The first thing a new listener sees.
pub fn choose(ctx: &mut Context) -> Option<Skin> {
    let s = ctx.screen;
    let w = (s.width() - 64.).min(820.);
    let h = cards_height(w);
    let area = Rect::from_center_size(s.center(), vec2(w, h + 104.));
    region(ctx, "choose-skin", area, |ui| {
        center(ui, sub(area, 0., 0., w, 44.), tr("How should WESTFY look?"), 32., Weight::Bold, WHITE);
        center(ui, sub(area, 0., 48., w, 24.), tr("You can switch at any time in Settings."), 15., Weight::Regular, MUTED);
        cards(ui, sub(area, 0., 104., w, h), None)
    })
}
/// Remembers the choice of somebody who has not signed in yet. Afterwards [`Desk::save`] does.
pub fn store(skin: Skin) {
    let dir = user_data::data_dir();
    let path = dir.join("interface.json");
    let old = std::fs::read(&path).ok();
    let mut all = old.as_ref().and_then(|b| serde_json::from_slice::<serde_json::Map<_, _>>(b).ok()).unwrap_or_else(|| {
        // What cannot be read is kept, like [`Desk::new`] does.
        if old.is_some() {
            let _ = std::fs::copy(&path, path.with_extension("json.bak"));
        }
        Default::default()
    });
    all.insert("skin".into(), serde_json::json!(skin));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(path, serde_json::Value::Object(all).to_string());
}

impl Desk {
    pub fn set_skin(&mut self, ctx: &mut Context, skin: Skin) {
        if css::spotify() && skin != Skin::Spotify && self.editing_mix() {
            self.request_mix_action(mixer::MixAction::ChangeSkin(skin), ctx);
            return;
        }
        self.extra.skin = Some(skin);
        self.look = Look::of(skin);
        css::set_skin(skin);
        css::set_palette(self.extra.glass_color, self.extra.spotify_color);
        self.look.apply(ctx);
        // Only one of the two keeps blurred covers.
        self.art.clear(ctx);
        ctx.close_popups();
        // The page this was chosen on would vanish under them.
        if self.v.pane == Pane::Lyrics {
            self.v.pane = Pane::None
        }
        self.save();
        ctx.request_repaint()
    }
    pub fn set_theme_color(&mut self, ctx: &mut Context, color: ThemeColor) {
        if self.extra.skin == Some(Skin::Spotify) {
            self.extra.spotify_color = color;
        } else {
            self.extra.glass_color = color;
        }
        css::set_palette(self.extra.glass_color, self.extra.spotify_color);
        self.look.apply(ctx);
        self.save();
        ctx.request_repaint()
    }
}

#[test]
fn a_choice_before_signing_in_keeps_the_other_settings() {
    let before = serde_json::json!({ "skin": Skin::Spotify, "zoom": 1 });
    let extra: Extras = serde_json::from_value(before).unwrap();
    assert_eq!((extra.skin, extra.zoom, extra.lyric_size), (Some(Skin::Spotify), 1, 1));
    assert_eq!(serde_json::from_str::<Extras>("{}").unwrap().skin, None, "older settings ask once");
}
