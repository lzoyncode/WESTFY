use super::*;
use rust_glass::winit::window::ResizeDirection;

/// Height of the strip that moves the window, in points.
const STRIP: f32 = 36.;
/// Width kept free for the window controls at the right end of the strip.
const CONTROLS: f32 = 105.;
pub const OWN_FRAME: bool = !cfg!(target_os = "macos");

#[cfg(windows)]
use rust_glass::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attr: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
pub fn show_minimized(w: &Window) {
    if let Ok(handle) = w.window_handle() {
        if let RawWindowHandle::Win32(raw) = handle.as_raw() {
            unsafe {
                let _ = ShowWindow(HWND(raw.hwnd.get() as _), SW_SHOWMINNOACTIVE);
            }
            return;
        }
    }
    w.set_visible(true);
    w.set_minimized(true);
}

/// Zoom of the interface in percent. The title strip grows with it, and the hit test below
/// learns it from here.
#[cfg(windows)]
static ZOOM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);

// Native non-client hit tests run before press/move events can be batched
// by the frame limiter. No Rust pointers are retained by the window.
#[cfg(windows)]
pub fn native_frame(w: &Window, enabled: bool) {
    if let Ok(handle) = w.window_handle() {
        if let RawWindowHandle::Win32(raw) = handle.as_raw() {
            let hwnd = HWND(raw.hwnd.get() as _);
            unsafe {
                if enabled {
                    let _ = SetWindowSubclass(hwnd, Some(test_frame), 1, 0);
                    // Windows 11 DWM rounds the borderless window corners.
                    let corner: i32 = 2; // DWMWCP_ROUND
                    let _ = DwmSetWindowAttribute(
                        hwnd.0 as isize,
                        33, // DWMWA_WINDOW_CORNER_PREFERENCE
                        (&corner as *const i32).cast(),
                        std::mem::size_of::<i32>() as u32,
                    );
                } else {
                    let _ = RemoveWindowSubclass(hwnd, Some(test_frame), 1);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn native_frame(_w: &Window, _enabled: bool) {}

#[cfg(windows)]
unsafe extern "system" fn test_frame(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(test_frame), id);
    }
    if msg == WM_NCHITTEST {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok() {
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
            let x = (lp.0 as i16 as i32 - r.left) as f32 / scale;
            let y = ((lp.0 >> 16) as i16 as i32 - r.top) as f32 / scale;
            let w = (r.right - r.left) as f32 / scale;
            let h = (r.bottom - r.top) as f32 / scale;
            if !IsZoomed(hwnd).as_bool() {
                let edge = match (x < 7., x > w - 7., y < 7., y > h - 7.) {
                    (true, _, true, _) => Some(HTTOPLEFT),
                    (true, _, _, true) => Some(HTBOTTOMLEFT),
                    (_, true, true, _) => Some(HTTOPRIGHT),
                    (_, true, _, true) => Some(HTBOTTOMRIGHT),
                    (true, _, _, _) => Some(HTLEFT),
                    (_, true, _, _) => Some(HTRIGHT),
                    (_, _, true, _) => Some(HTTOP),
                    (_, _, _, true) => Some(HTBOTTOM),
                    _ => None,
                };
                if let Some(code) = edge {
                    return LRESULT(code as isize);
                }
            }
            let zoom = ZOOM.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.;
            if y < STRIP * zoom && x < w - CONTROLS * zoom {
                return LRESULT(HTCAPTION as isize);
            }
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// What the user asked the window to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Minimize,
    /// Maximize, or restore a maximized window.
    Maximize,
    Close,
    Move,
    Resize(ResizeDirection),
    Menu(Vec2),
}

/// What part of the window frame a point is on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Edge(ResizeDirection),
    Caption,
    Controls,
    Client,
}

/// Thickness of the edges that resize the window, and how far a corner
/// reaches along them.
const EDGE: f32 = 7.;
const CORNER: f32 = 16.;

fn zone(p: Vec2, size: Vec2, maximized: bool) -> Zone {
    use ResizeDirection::*;
    let (right, bottom) = (size.x - p.x, size.y - p.y);
    if !maximized && p.x.min(p.y).min(right).min(bottom) < EDGE {
        let (n, s) = (p.y < CORNER, bottom < CORNER);
        let (w, e) = (p.x < CORNER, right < CORNER);
        return Zone::Edge(match (n, s, w, e) {
            (true, _, true, _) => NorthWest,
            (true, _, _, true) => NorthEast,
            (_, true, true, _) => SouthWest,
            (_, true, _, true) => SouthEast,
            (true, ..) => North,
            (_, true, ..) => South,
            (_, _, true, _) => West,
            _ => East,
        });
    }
    match p.y < STRIP {
        true if right > CONTROLS => Zone::Caption,
        true => Zone::Controls,
        false => Zone::Client,
    }
}

fn resize_cursor(d: ResizeDirection) -> rust_glass::context::Cursor {
    use rust_glass::context::Cursor::*;
    use ResizeDirection::*;
    match d {
        East | West => ResizeHorizontal,
        North | South => ResizeVertical,
        NorthWest | SouthEast => ResizeNwSe,
        NorthEast | SouthWest => ResizeNeSw,
    }
}

/// Moving and resizing for a window without native hit tests.
fn frame(ui: &mut Ui, maximized: bool) -> Option<Action> {
    let a = ui.ctx.screen;
    let size = vec2(a.width(), a.height());
    let id = ui.make_id("caption");
    let bar = ui.interact(id, rect(0., 0., size.x - CONTROLS, STRIP), Sense::Drag);
    if bar.secondary_clicked {
        return bar.pointer.map(Action::Menu);
    }
    // The compositor takes the pointer once a move starts, so wait for the
    // pointer to leave the spot. That keeps double clicks working.
    let armed = id.with("armed");
    if bar.pressed {
        ui.ctx.set(armed, !bar.double_clicked);
        if bar.double_clicked {
            return Some(Action::Maximize);
        }
    }
    let from = ui.ctx.input.press_origin;
    if bar.held && bar.pointer.is_some_and(|p| (p - from).length() > 3.) && ui.ctx.get(armed) {
        ui.ctx.set(armed, false);
        return Some(Action::Move);
    }
    if maximized {
        return None;
    }
    let id = ui.make_id("edge");
    let mut action = None;
    for r in [
        rect(0., 0., size.x, EDGE),
        rect(0., size.y - EDGE, size.x, EDGE),
        rect(0., 0., EDGE, size.y),
        rect(size.x - EDGE, 0., EDGE, size.y),
    ] {
        let r = ui.interact(id, r, Sense::Drag);
        let Some(p) = r.pointer.filter(|_| r.hovered || r.pressed) else {
            continue;
        };
        if let Zone::Edge(d) = zone(if r.pressed { from } else { p }, size, false) {
            ui.ctx.cursor = resize_cursor(d);
            if r.pressed {
                action = Some(Action::Resize(d));
            }
        }
    }
    action
}

/// Title and window buttons. `native` leaves moving and resizing to the
/// system.
pub fn strip(ctx: &mut Context, maximized: bool, native: bool) -> Option<Action> {
    strip_with_update(ctx, maximized, native, None).0
}

pub fn strip_with_update(
    ctx: &mut Context,
    maximized: bool,
    native: bool,
    update_version: Option<&str>,
) -> (Option<Action>, bool) {
    let a = ctx.screen;
    let id = Id::new("chrome");
    // Above modal scrims, so an open dialog never traps the window.
    let layer = ctx.layer(id, Order::Popup);
    let mut ui = Ui::new(ctx, layer, id, a);
    let mut action = if native {
        None
    } else {
        frame(&mut ui, maximized)
    };
    {
        let mut p = ui.painter();
        let mark_c = accent_color().lerp(text_color(), 0.35);
        for (i, (cy, h)) in [(18.5, 10.5), (21.5, 8.0), (19.0, 7.5), (21.5, 8.0), (18.5, 10.5)]
            .into_iter()
            .enumerate()
        {
            let r = Rect::from_center_size(vec2(9.0 + i as f32 * 2.6, cy), vec2(1.7, h));
            p.fill(r, Corner::Capsule, mark_c);
        }
    }
    text(
        &mut ui,
        rect(25., 7., 100., 26.),
        "WESTFY",
        13.,
        Weight::Bold,
        text_color(),
    );
    let mut update_clicked = false;
    if let Some(ver) = update_version {
        let label = tf("Update · v{version}", &[("version", ver)]);
        let w = (ui.ctx.measure(&label, 12., Weight::Semibold).x + 28.).clamp(96., 210.);
        let pill_r = rect(a.right() - 110. - w, 8., w, 26.);
        let (r, h) = hit(&mut ui, "title-update", pill_r, tr("Update Now"));
        let d = press(&mut ui, &r);
        let body = pill_r.shrink(d * 1.2);
        let acc = accent_color();
        let mut p = ui.painter();
        p.shadow(body, Corner::Capsule, 8., acc.fade(0.28 + 0.14 * h));
        p.fill(body, Corner::Capsule, acc.lerp(Color::WHITE, h * 0.16));
        drop(p);
        center(&mut ui, body, &label, 12., Weight::Semibold, ink_color());
        update_clicked = r.clicked();
    }
    let bar = rect(a.right() - 102., 8., 92., 26.);
    let over = ui.interact(ui.make_id("bar"), bar, Sense::Hover).hovered;
    let theme = css::active();
    let idle = theme.icon_color.unwrap_or_else(muted_color);
    let mut cells = Vec::with_capacity(3);
    for (n, (label, kind)) in [
        (tr("Minimize window"), Action::Minimize),
        (
            if maximized {
                tr("Restore window")
            } else {
                tr("Maximize window")
            },
            Action::Maximize,
        ),
        (tr("Close window"), Action::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let b = rect(bar.left() + 1. + n as f32 * 30., bar.top(), 30., bar.height());
        let (r, h) = hit(&mut ui, n, b, label);
        let d = press(&mut ui, &r);
        if r.hovered {
            tooltip(ui.ctx, r.id, r.rect, label)
        }
        if r.clicked() {
            action = Some(kind)
        }
        cells.push((b, h, d, kind, r.hovered));
    }
    let lit = over || cells.iter().any(|c| c.4);
    let lit = ui
        .ctx
        .animate_bool(id.with("lit"), lit, Tuning::SNAP)
        .clamp(0., 1.);
    let square = ui
        .ctx
        .animate_bool(id.with("max"), maximized, Tuning::SNAP)
        .clamp(0., 1.);
    surface(&mut ui, bar, 13., lit);
    for (b, h, d, kind, _) in cells {
        let close = kind == Action::Close;
        let back = if close {
            Color::hex(0xff6b7d).fade(0.62)
        } else {
            theme
                .icon_hover_bg
                .unwrap_or_else(|| accent_color().fade(0.26))
        };
        let c = idle.lerp(text_color(), h.max(lit * 0.4));
        let m = b.center();
        let mut p = ui.painter();
        p.fill(
            b.shrink2(vec2(2., 3.)).shrink(1.5 * d),
            Corner::Capsule,
            back.fade((h * (1. + 0.3 * d)).min(1.)),
        );
        let z = 4.5 - 0.5 * d;
        match kind {
            Action::Minimize => p.line(m - vec2(z, 0.), m + vec2(z, 0.), 1.4, c),
            Action::Maximize => {
                // Restoring brings a second window out from behind.
                let z = z + 0.5 * square;
                let k = square * 1.3;
                let front = Rect::from_center_size(m + vec2(-k, k), Vec2::splat((z - k) * 2.));
                p.stroke(front, 2.4 - 0.6 * square, 1.4, c);
                if square > 0.01 {
                    let c = c.fade(square);
                    let (r, t) = (m.x + z, m.y - z);
                    let turn = std::f32::consts::FRAC_PI_2;
                    p.line(vec2(m.x - z + 3.4, t), vec2(r - 2.2, t), 1.4, c);
                    p.arc(vec2(r - 2.2, t + 2.2), 2.2, 1.4, -turn, turn, c, c);
                    p.line(vec2(r, t + 2.2), vec2(r, m.y + z - 3.4), 1.4, c);
                }
            }
            _ => {
                let z = z - 0.4;
                p.line(m - vec2(z, z), m + vec2(z, z), 1.4, c);
                p.line(m + vec2(-z, z), m + vec2(z, -z), 1.4, c);
            }
        }
    }
    (action, update_clicked)
}

/// Draws the window controls and carries out what they ask for.
pub fn controls(ctx: &mut Context, w: &Window) {
    let _ = controls_with_update(ctx, w, None);
}

pub fn controls_with_update(
    ctx: &mut Context,
    w: &Window,
    update_version: Option<&str>,
) -> bool {
    #[cfg(windows)]
    {
        let zoom = ctx.pixels_per_point / w.scale_factor() as f32;
        ZOOM.store((zoom * 100.).round() as u32, std::sync::atomic::Ordering::Relaxed);
    }
    if !OWN_FRAME || w.fullscreen().is_some() {
        return false;
    }
    let (action, update_clicked) = strip_with_update(ctx, w.is_maximized(), cfg!(windows), update_version);
    let Some(action) = action else {
        return update_clicked;
    };
    let result = match action {
        Action::Minimize => {
            w.set_minimized(true);
            Ok(())
        }
        Action::Maximize => {
            w.set_maximized(!w.is_maximized());
            Ok(())
        }
        Action::Close => {
            ctx.host_commands
                .push(rust_glass::context::HostCommand::Close);
            Ok(())
        }
        // The compositor keeps the release of a press that moves or resizes.
        Action::Move if ctx.hand_off_press() => w.drag_window(),
        Action::Resize(d) if ctx.hand_off_press() => w.drag_resize_window(d),
        Action::Move | Action::Resize(_) => Ok(()),
        Action::Menu(p) => {
            let p = p * ctx.pixels_per_point;
            w.show_window_menu(rust_glass::winit::dpi::PhysicalPosition::new(p.x, p.y));
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("window: {e}")
    }
    update_clicked
}

/// Rounded five-bar W-wave mark matching the native title strip and WESTFY logo.
pub fn app_icon() -> rust_glass::WindowIcon {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    let bars: [(f32, f32, f32); 5] = [
        (13.5, 29.5, 12.5),
        (22.5, 38.5, 9.5),
        (31.5, 30.5, 8.5),
        (40.5, 38.5, 9.5),
        (49.5, 29.5, 12.5),
    ];
    for y in 0..64 {
        for x in 0..64 {
            let xf = x as f32;
            let yf = y as f32;
            let dx = (xf - 31.5).abs();
            let dy = (yf - 31.5).abs();
            let dist = ((dx - 15.).max(0.)).hypot((dy - 15.).max(0.));
            let alpha = ((16.5 - dist).clamp(0., 1.) * 255.) as u8;
            let mut bar_cov = 0.0f32;
            for (cx, cy, half) in bars {
                let d = (xf - cx).hypot((yf - cy).abs().sub_or_zero(half));
                bar_cov = bar_cov.max((3.6 - d).clamp(0., 1.));
            }
            let t = ((xf + yf) / 126.).clamp(0., 1.);
            let br = 50. + 68. * t;
            let bg = 26. + 38. * t;
            let bb = 138. + 107. * t;
            let fr = 250. - 20. * t;
            let fg = 245. - 27. * t;
            let fb = 255.;
            let r = (br + (fr - br) * bar_cov).round() as u8;
            let g = (bg + (fg - bg) * bar_cov).round() as u8;
            let b = (bb + (fb - bb) * bar_cov).round() as u8;
            rgba.extend_from_slice(&[r, g, b, alpha]);
        }
    }
    rust_glass::WindowIcon {
        width: 64,
        height: 64,
        rgba,
    }
}

trait SubOrZero {
    fn sub_or_zero(self, v: f32) -> f32;
}
impl SubOrZero for f32 {
    fn sub_or_zero(self, v: f32) -> f32 {
        (self - v).max(0.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_glass::{context::Cursor, headless::Headless, input::Event as E};
    use ResizeDirection::*;

    #[test]
    fn zones_cover_edges_corners_caption_and_controls() {
        let size = vec2(800., 600.);
        let at = |x, y| zone(vec2(x, y), size, false);
        for (x, y, d) in [
            (2., 300., West),
            (798., 300., East),
            (400., 3., North),
            (400., 598., South),
            (1., 1., NorthWest),
            // Corners reach along both edges.
            (12., 2., NorthWest),
            (2., 12., NorthWest),
            (799., 1., NorthEast),
            (3., 590., SouthWest),
            (795., 595., SouthEast),
            // Above the controls the edge still resizes.
            (750., 4., North),
        ] {
            assert_eq!(at(x, y), Zone::Edge(d), "{x} {y}");
        }
        assert_eq!(at(400., 20.), Zone::Caption);
        assert_eq!(at(694., 20.), Zone::Caption);
        assert_eq!(at(696., 20.), Zone::Controls);
        assert_eq!(at(785., 20.), Zone::Controls);
        assert_eq!(at(400., 36.), Zone::Client);
        assert_eq!(at(8., 300.), Zone::Client);
    }

    #[test]
    fn a_maximized_window_has_no_edges() {
        let size = vec2(800., 600.);
        assert_eq!(zone(vec2(0., 0.), size, true), Zone::Caption);
        assert_eq!(zone(vec2(799., 0.), size, true), Zone::Controls);
        assert_eq!(zone(vec2(0., 599.), size, true), Zone::Client);
    }

    /// Runs one frame of the strip without a GPU.
    fn frame_at(ctx: &mut Context, time: f64, maximized: bool, ev: &[E]) -> Option<Action> {
        ctx.begin_frame(vec2(800., 600.), 1., time, ev);
        let action = strip(ctx, maximized, false);
        if matches!(action, Some(Action::Move | Action::Resize(_))) {
            assert!(ctx.hand_off_press());
        }
        ctx.end_frame();
        action
    }

    #[test]
    fn caption_moves_once_and_leaves_no_press_behind() {
        let mut c = Context::new();
        let at = |x, y| E::PointerMoved(vec2(x, y));
        frame_at(&mut c, 0., false, &[]);
        assert_eq!(frame_at(&mut c, 1., false, &[at(300., 20.), E::PointerDown]), None);
        assert_eq!(frame_at(&mut c, 1.1, false, &[at(302., 20.)]), None);
        assert_eq!(frame_at(&mut c, 1.2, false, &[at(309., 22.)]), Some(Action::Move));
        // No release arrives: the compositor has it.
        assert!(!c.input.down && !c.any_active());
        assert_eq!(frame_at(&mut c, 1.3, false, &[at(330., 25.)]), None);
        frame_at(&mut c, 1.4, false, &[E::PointerLeft]);
        assert!(c.input.pointer.is_none());
        // The next click works as usual.
        frame_at(&mut c, 2., false, &[at(713., 20.)]);
        frame_at(&mut c, 2.1, false, &[E::PointerDown]);
        assert_eq!(frame_at(&mut c, 2.2, false, &[E::PointerUp]), Some(Action::Minimize));
    }

    #[test]
    fn caption_double_click_maximizes_without_a_move() {
        let mut c = Context::new();
        let at = |x, y| E::PointerMoved(vec2(x, y));
        frame_at(&mut c, 0., false, &[]);
        assert_eq!(frame_at(&mut c, 1., false, &[at(300., 20.), E::PointerDown]), None);
        frame_at(&mut c, 1.05, false, &[E::PointerUp]);
        assert_eq!(frame_at(&mut c, 1.2, false, &[E::PointerDown]), Some(Action::Maximize));
        assert_eq!(frame_at(&mut c, 1.25, true, &[at(320., 30.)]), None);
        frame_at(&mut c, 1.3, true, &[E::PointerUp]);
        assert_eq!(
            frame_at(&mut c, 2., true, &[E::SecondaryDown]),
            Some(Action::Menu(vec2(320., 30.)))
        );
    }

    #[test]
    fn edges_resize_on_press_unless_maximized() {
        let mut c = Context::new();
        let press = [E::PointerMoved(vec2(798., 598.)), E::PointerDown];
        frame_at(&mut c, 0., false, &[]);
        frame_at(&mut c, 0.5, false, &press[..1]);
        assert_eq!(c.cursor, Cursor::ResizeNwSe);
        assert_eq!(frame_at(&mut c, 1., false, &press), Some(Action::Resize(SouthEast)));
        assert!(!c.input.down && !c.any_active());
        let mut c = Context::new();
        frame_at(&mut c, 0., true, &[]);
        assert_eq!(frame_at(&mut c, 1., true, &press), None);
        assert_eq!(c.cursor, Cursor::Default);
    }

    #[test]
    fn a_widget_over_the_strip_wins() {
        let mut c = Context::new();
        for (t, ev) in [
            (0., vec![]),
            (1., vec![E::PointerMoved(vec2(300., 20.)), E::PointerDown]),
            (1.1, vec![E::PointerMoved(vec2(320., 20.))]),
        ] {
            c.begin_frame(vec2(800., 600.), 1., t, &ev);
            assert_eq!(strip(&mut c, false, false), None);
            let layer = c.layer(Id::new("menu"), Order::Popup);
            let r = rect(200., 10., 200., 200.);
            c.interact(Id::new("menu-item"), r, r, layer, Sense::Click);
            c.end_frame();
        }
        assert!(c.is_active(Id::new("menu-item")));
    }

    struct Demo(ImageId, bool);
    impl App for Demo {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            background(ctx, self.0, 0x8056fa);
            strip(ctx, self.1, false);
        }
    }

    #[test]
    #[ignore = "renders the window controls on a GPU"]
    fn control_shots() {
        let Some(dir) = std::env::var_os("RUSTIFY_SETUP_SHOTS").map(PathBuf::from) else {
            return;
        };
        let mut host = Headless::new(1520, 240, 2.).unwrap();
        host.ctx.theme.dark = true;
        host.ctx.theme.focus_ring = false;
        let mut app = Demo(glow(&mut host.ctx), false);
        let mut shot = |maximized: bool, at: Option<Vec2>, down: bool, name: &str| {
            app.1 = maximized;
            host.step(&mut app, 0.02, &[E::PointerUp, at.map_or(E::PointerLeft, E::PointerMoved)]);
            host.settle(&mut app, 1.);
            if down {
                host.step(&mut app, 0.02, &[E::PointerDown]);
                host.settle(&mut app, 0.5);
            }
            let img = image::RgbaImage::from_raw(1520, 240, host.pixels()).unwrap();
            if name == "normal" {
                img.save(dir.join("strip.png")).unwrap();
            }
            image::imageops::crop_imm(&img, 1220, 0, 300, 150)
                .to_image()
                .save(dir.join(format!("{name}.png")))
                .unwrap();
        };
        shot(false, None, false, "normal");
        shot(true, None, false, "maximized");
        shot(false, Some(vec2(674., 21.)), false, "hover-minimize");
        shot(false, Some(vec2(704., 21.)), false, "hover-maximize");
        shot(true, Some(vec2(704., 21.)), false, "hover-restore");
        shot(false, Some(vec2(734., 21.)), false, "hover-close");
        shot(false, Some(vec2(734., 21.)), true, "press-close");
    }
}
