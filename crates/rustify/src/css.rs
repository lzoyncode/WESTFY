use crate::model::{Skin, ThemeColor};
use rust_glass::{prelude::*, winit::window::Window};
use rustify_core::user_data;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CustomTheme {
    pub bg_top: Option<Color>,
    pub bg_bottom: Option<Color>,
    pub bg_glow: Option<Color>,
    pub wallpaper_opacity: Option<f32>,
    pub bg_overlay_opacity: Option<f32>,
    pub bg_image_hash: u64,
    pub bg_image_opacity: Option<f32>,
    pub bg_image_blur: Option<f32>,

    pub accent: Option<Color>,
    pub text: Option<Color>,
    pub muted: Option<Color>,
    pub faint: Option<Color>,
    pub ink: Option<Color>,

    pub button_bg: Option<Color>,
    pub button_bg_bottom: Option<Color>,
    pub button_hover_bg: Option<Color>,
    pub button_color: Option<Color>,
    pub button_border: Option<Color>,
    pub button_opacity: Option<f32>,

    pub button_active_bg: Option<Color>,
    pub button_active_bg_bottom: Option<Color>,
    pub button_active_color: Option<Color>,
    pub play_bg: Option<Color>,
    pub play_bg_bottom: Option<Color>,
    pub play_color: Option<Color>,

    pub icon_color: Option<Color>,
    pub icon_hover_bg: Option<Color>,

    pub panel_bg: Option<Color>,
    pub surface_bg: Option<Color>,
    pub surface_bg_bottom: Option<Color>,
    pub surface_border: Option<Color>,
    pub surface_opacity: Option<f32>,
    pub glass_tint: Option<f32>,
    pub glass_opacity: Option<f32>,
    pub blur: Option<f32>,
}

impl CustomTheme {
    pub fn has_custom_bg(&self) -> bool {
        self.bg_top.is_some() || self.bg_bottom.is_some()
    }
    /// Colors of the Spotify desktop app with an optional accent palette.
    fn spotify_palette(color: ThemeColor) -> Self {
        let hex = |v| Some(Color::hex(v));
        let clear = Some(Color::TRANSPARENT);
        let (bg, panel, surface, btn, hover, accent, play_bottom, ink) = match color {
            ThemeColor::Default => (
                0x000000, 0x121212, 0x1f1f1f, 0x2a2a2a, 0x3a3a3a, 0x1ed760, 0x1ed760, 0x000000,
            ),
            ThemeColor::Emerald => (
                0x030906, 0x0b1610, 0x13241b, 0x192f23, 0x234031, 0x18e87e, 0x10c468, 0x031f10,
            ),
            ThemeColor::Violet => (
                0x06040d, 0x120d20, 0x1c1530, 0x241c3d, 0x312652, 0xa97aff, 0x8b54ff, 0x120629,
            ),
            ThemeColor::Ocean => (
                0x03070e, 0x0b1422, 0x132136, 0x1a2c47, 0x243b5e, 0x45a3ff, 0x2282eb, 0x041529,
            ),
            ThemeColor::Crimson => (
                0x0b0305, 0x180b0e, 0x261217, 0x33181f, 0x45212a, 0xff5263, 0xe63547, 0x240408,
            ),
            ThemeColor::Rose => (
                0x0a0408, 0x180c14, 0x261320, 0x331a2b, 0x45233b, 0xff70b8, 0xe84d9c, 0x240515,
            ),
            ThemeColor::Sunset => (
                0x0b0602, 0x181008, 0x261a0e, 0x332313, 0x45301a, 0xffaa3b, 0xe88b1a, 0x241202,
            ),
            ThemeColor::Cyan => (
                0x02090a, 0x09171a, 0x10262b, 0x163339, 0x1f454d, 0x22e6de, 0x10bfb8, 0x022120,
            ),
        };
        let is_default = color == ThemeColor::Default;
        Self {
            bg_top: hex(bg),
            bg_bottom: hex(bg),
            bg_glow: clear,
            accent: hex(accent),
            text: hex(0xffffff),
            muted: hex(0xb3b3b3),
            faint: hex(0x7c7c7c),
            ink: hex(ink),
            button_bg: hex(btn),
            button_hover_bg: hex(hover),
            button_border: clear,
            button_active_bg: hex(if is_default { 0xffffff } else { accent }),
            button_active_color: hex(ink),
            play_bg: hex(accent),
            play_bg_bottom: hex(play_bottom),
            play_color: hex(ink),
            icon_hover_bg: clear,
            panel_bg: hex(panel),
            surface_bg: hex(surface),
            surface_border: clear,
            ..Default::default()
        }
    }
    /// Liquid Glass color palette; `Default` preserves the original dynamic artwork look.
    fn glass_palette(color: ThemeColor) -> Self {
        let hex = |v| Some(Color::hex(v));
        let (bg_top, bg_bottom, glow, accent, play_top, play_bottom, ink) = match color {
            ThemeColor::Default => return Self::default(),
            ThemeColor::Emerald => (
                0x103324, 0x050f0a, 0x1ee885, 0x6bf5b4, 0xb8ffdc, 0x4ce69e, 0x062415,
            ),
            ThemeColor::Violet => (
                0x2f1659, 0x0a0514, 0x9c57ff, 0xd5a6ff, 0xead4ff, 0xb37aff, 0x1c0a38,
            ),
            ThemeColor::Ocean => (
                0x102b4f, 0x050b14, 0x3898ff, 0x82caff, 0xd1ebff, 0x6ebdff, 0x061c36,
            ),
            ThemeColor::Crimson => (
                0x3d101a, 0x110407, 0xff455b, 0xff8592, 0xffd4d9, 0xff7080, 0x2b060c,
            ),
            ThemeColor::Rose => (
                0x3b142e, 0x10050d, 0xff5eb3, 0xff9fd3, 0xffdcf0, 0xff82c6, 0x2b071d,
            ),
            ThemeColor::Sunset => (
                0x3d230c, 0x110903, 0xff9e2c, 0xffc675, 0xffe6bf, 0xffb04a, 0x291403,
            ),
            ThemeColor::Cyan => (
                0x0d3138, 0x040e11, 0x1ce0d8, 0x7df7f2, 0xcffffc, 0x5cebe5, 0x042625,
            ),
        };
        let acc = Color::hex(accent);
        Self {
            bg_top: hex(bg_top),
            bg_bottom: hex(bg_bottom),
            bg_glow: Some(Color::hex(glow).fade(0.42)),
            wallpaper_opacity: Some(0.56),
            accent: Some(acc),
            ink: hex(ink),
            play_bg: hex(play_top),
            play_bg_bottom: hex(play_bottom),
            play_color: hex(ink),
            button_active_bg: hex(play_top),
            button_active_bg_bottom: hex(play_bottom),
            button_active_color: hex(ink),
            icon_hover_bg: Some(acc.fade(0.24)),
            surface_border: Some(acc.fade(0.18)),
            ..Default::default()
        }
    }
    /// These colors, and those of `base` where there are none.
    fn over(self, base: Self) -> Self {
        macro_rules! merge {
            ($($field:ident)*) => { Self { $($field: self.$field.or(base.$field)),* , bg_image_hash: if self.bg_image_hash != 0 { self.bg_image_hash } else { base.bg_image_hash } } };
        }
        merge!(bg_top bg_bottom bg_glow wallpaper_opacity bg_overlay_opacity bg_image_opacity bg_image_blur accent text muted faint ink
            button_bg button_bg_bottom button_hover_bg button_color button_border button_opacity
            button_active_bg button_active_bg_bottom button_active_color play_bg play_bg_bottom play_color
            icon_color icon_hover_bg panel_bg surface_bg surface_bg_bottom surface_border surface_opacity
            glass_tint glass_opacity blur)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedCss {
    pub theme: CustomTheme,
    pub bg_image: Option<String>,
}

thread_local! {
    static ACTIVE_THEME: RefCell<CustomTheme> = RefCell::new(CustomTheme::default());
    static ACTIVE_BG_IMAGE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// What the listener's own file says, without the colors of the version below it.
    static OWN: Cell<CustomTheme> = Cell::new(CustomTheme::default());
    static OWN_BG_IMAGE: RefCell<Option<String>> = const { RefCell::new(None) };
    static SKIN: Cell<Skin> = const { Cell::new(Skin::Glass) };
    static GLASS_COLOR: Cell<ThemeColor> = const { Cell::new(ThemeColor::Default) };
    static SPOTIFY_COLOR: Cell<ThemeColor> = const { Cell::new(ThemeColor::Default) };
}

pub fn active() -> CustomTheme {
    ACTIVE_THEME.with(|cell| *cell.borrow())
}

pub fn active_bg_image() -> Option<String> {
    ACTIVE_BG_IMAGE.with(|cell| cell.borrow().clone())
}

pub fn set_active_parsed(parsed: ParsedCss) {
    OWN.set(parsed.theme);
    OWN_BG_IMAGE.with(|cell| *cell.borrow_mut() = parsed.bg_image.clone());
    let base = if spotify() {
        CustomTheme::spotify_palette(SPOTIFY_COLOR.get())
    } else {
        CustomTheme::glass_palette(GLASS_COLOR.get())
    };
    let theme = parsed.theme.over(base);
    ACTIVE_THEME.with(|cell| *cell.borrow_mut() = theme);
    ACTIVE_BG_IMAGE.with(|cell| *cell.borrow_mut() = parsed.bg_image);
}

pub fn set_active(theme: CustomTheme) {
    set_active_parsed(ParsedCss {
        theme,
        bg_image: None,
    });
}

/// Whether the Spotify version of the interface is drawn.
pub fn spotify() -> bool {
    SKIN.get() == Skin::Spotify
}

pub fn set_skin(skin: Skin) {
    if SKIN.replace(skin) != skin {
        set_active_parsed(ParsedCss {
            theme: OWN.get(),
            bg_image: OWN_BG_IMAGE.with(|cell| cell.borrow().clone()),
        });
    }
}

pub fn set_palette(glass: ThemeColor, spotify_col: ThemeColor) {
    let g_changed = GLASS_COLOR.replace(glass) != glass;
    let s_changed = SPOTIFY_COLOR.replace(spotify_col) != spotify_col;
    if g_changed || s_changed {
        set_active_parsed(ParsedCss {
            theme: OWN.get(),
            bg_image: OWN_BG_IMAGE.with(|cell| cell.borrow().clone()),
        });
    }
}

pub fn apply_to_context(ctx: &mut Context, default_accent: Color) {
    let t = active();
    ctx.theme.accent = t.accent.unwrap_or(default_accent);
    if let Some(tint) = t.glass_tint.or(t.glass_opacity) {
        ctx.theme.glass_tint = tint.clamp(0.0, 1.0);
    }
    if let Some(blur) = t.blur {
        let thick = blur.max(0.0);
        ctx.theme.thick.blur = thick;
        ctx.theme.regular.blur = (thick * 0.75).max(0.0);
    }
}

pub const THEME_STORE_URL: &str = "https://lzoynwest.com.tr/#magaza";

pub fn default_css_path() -> PathBuf {
    user_data::data_dir().join("custom.css")
}

pub fn is_css_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("css"))
}

static RELOAD_NEEDED: AtomicBool = AtomicBool::new(false);

pub fn request_reload() {
    RELOAD_NEEDED.store(true, Ordering::Release);
}

pub fn take_reload() -> bool {
    RELOAD_NEEDED.swap(false, Ordering::AcqRel)
}

fn extract_theme_name(raw: &str) -> Option<String> {
    for line in raw.lines().take(24) {
        let lower = line.to_ascii_lowercase();
        if let Some(pos) = lower.find("@westfy-name:") {
            let value = line[pos + "@westfy-name:".len()..]
                .trim()
                .trim_end_matches("*/")
                .trim()
                .trim_matches(['"', '\''])
                .trim();
            if !value.is_empty() {
                return Some(value.chars().take(64).collect());
            }
        }
    }
    None
}

/// Validates and copies a community `.css` file into `default_css_path()` cleanly.
pub fn import_css_file_to(source: &Path, dest: &Path) -> Result<Option<String>, String> {
    const MAX_CSS_BYTES: u64 = 3 * 1024 * 1024;
    let meta = std::fs::metadata(source).map_err(|e| format!("read theme: {e}"))?;
    if meta.len() == 0 || meta.len() > MAX_CSS_BYTES {
        return Err("invalid theme size".into());
    }
    let raw = std::fs::read_to_string(source).map_err(|e| format!("read utf8 css: {e}"))?;
    let (_, rules) = parse_css_with_stats(&raw);
    if rules == 0 {
        return Err("no valid css rules".into());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("theme dir: {e}"))?;
    }
    let tmp = dest.with_extension("css.tmp");
    std::fs::write(&tmp, raw.as_bytes()).map_err(|e| format!("write theme: {e}"))?;
    if let Err(e) = std::fs::rename(&tmp, dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("save theme: {e}"));
    }
    request_reload();
    Ok(extract_theme_name(&raw))
}

pub fn import_css_file(source: &Path) -> Result<Option<String>, String> {
    import_css_file_to(source, &default_css_path())
}

const TEMPLATE_CSS: &str = r#"/* WESTFY Custom CSS — changes apply immediately (hot-reload)
 *
 * Examples:
 *
 * :root {
 *   --bg-top: #181825;
 *   --bg-bottom: #11111b;
 *   --bg-glow: rgba(137, 180, 250, 0.35);
 *   --wallpaper-opacity: 0.25;
 *   --accent: #cba6f7;
 *   --text-color: #cdd6f4;
 *   --muted-color: #a6adc8;
 *   --glass-opacity: 0.22;
 *   --blur: 32px;
 * }
 *
 * body {
 *   background: linear-gradient(#1e1e2e, #11111b);
 * }
 *
 * button {
 *   background-color: rgba(255, 255, 255, 0.12);
 *   color: #ffffff;
 *   border-color: rgba(255, 255, 255, 0.18);
 *   opacity: 1.0;
 * }
 *
 * button:hover {
 *   background-color: rgba(203, 166, 247, 0.28);
 * }
 *
 * button.primary {
 *   background-color: #cba6f7;
 *   color: #11111b;
 * }
 *
 * .surface {
 *   background-color: rgba(255, 255, 255, 0.08);
 *   border-color: rgba(255, 255, 255, 0.12);
 *   opacity: 1.0;
 * }
 *
 * .glass {
 *   opacity: 0.22;
 *   backdrop-filter: blur(28px);
 * }
 */
"#;

pub fn ensure_template(path: &Path) {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, TEMPLATE_CSS);
    }
}

pub fn open_folder(path: &Path) {
    use std::process::Command;

    ensure_template(path);
    let Some(parent) = path.parent() else { return };
    #[cfg(windows)]
    {
        let mut explorer = Command::new("explorer.exe");
        if path.is_file() {
            explorer.arg(format!("/select,{}", path.display()));
        } else {
            explorer.arg(parent);
        }
        let _ = explorer.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let mut open = Command::new("open");
        if path.is_file() {
            open.arg("-R").arg(path);
        } else {
            open.arg(parent);
        }
        let _ = open.spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(parent).spawn();
}

/// Open a local file with the system default application.
pub fn open_file(path: &Path) {
    ensure_template(path);
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                operation: *const u16,
                file: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show: i32,
            ) -> isize;
        }
        let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let file: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

fn file_signature(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    Some((modified, meta.len()))
}

/// Lazily loads `custom.css` on the first enabled poll and watches it for
/// changes from a background thread. The file is never created or read while
/// the feature is disabled; a missing file simply keeps the default theme.
pub struct CssWatcher {
    path: PathBuf,
    enabled: bool,
    loaded: bool,
    started: bool,
    theme: ParsedCss,
    rx: mpsc::Receiver<ParsedCss>,
    tx: mpsc::Sender<ParsedCss>,
    window: Arc<Mutex<Option<Arc<Window>>>>,
    stop: Arc<AtomicBool>,
    watch_enabled: Arc<AtomicBool>,
}

impl CssWatcher {
    pub fn new(path: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            path,
            enabled: false,
            loaded: false,
            started: false,
            theme: ParsedCss::default(),
            rx,
            tx,
            window: Arc::new(Mutex::new(None)),
            stop: Arc::new(AtomicBool::new(false)),
            watch_enabled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_window(&self, w: Arc<Window>) {
        if let Ok(mut guard) = self.window.lock() {
            *guard = Some(w);
        }
    }

    pub fn clear_window(&self) {
        if let Ok(mut guard) = self.window.lock() {
            *guard = None;
        }
    }

    fn read_theme(path: &Path) -> ParsedCss {
        std::fs::read_to_string(path)
            .ok()
            .map(|raw| parse_css_full(&raw).0)
            .unwrap_or_default()
    }

    fn ensure_watcher(&mut self, mut last_sig: Option<(SystemTime, u64)>) {
        if self.started {
            return;
        }
        self.started = true;
        let path = self.path.clone();
        let tx = self.tx.clone();
        let window = self.window.clone();
        let stop = self.stop.clone();
        let enabled = self.watch_enabled.clone();
        let _ = std::thread::Builder::new()
            .name("westfy-css-watch".into())
            .spawn(move || {
                let mut pending: Option<(SystemTime, u64)> = None;
                while !stop.load(Ordering::Relaxed) {
                    if enabled.load(Ordering::Relaxed) {
                        let sig = file_signature(&path);
                        if sig != last_sig && enabled.load(Ordering::Relaxed) {
                            if sig.is_some() && pending != sig {
                                pending = sig;
                                std::thread::sleep(Duration::from_millis(180));
                                continue;
                            }
                            pending = None;
                            last_sig = sig;
                            let theme = if sig.is_some() {
                                // A save can truncate the file before writing it.
                                // Ignore a snapshot that changes while it is read.
                                let before = file_signature(&path);
                                let theme = Self::read_theme(&path);
                                if before != file_signature(&path) {
                                    continue;
                                }
                                theme
                            } else {
                                ParsedCss::default()
                            };
                            if tx.send(theme).is_err() {
                                break;
                            }
                            if let Ok(guard) = window.lock() {
                                if let Some(w) = guard.as_ref() {
                                    w.request_redraw();
                                }
                            }
                        } else if sig == last_sig {
                            pending = None;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(180));
                }
            });
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            self.enabled = enabled;
            self.watch_enabled.store(enabled, Ordering::Relaxed);
            if !enabled {
                self.theme = ParsedCss::default();
                self.loaded = false;
            }
            self.sync_active();
        }
    }

    pub fn force_reload(&mut self) -> bool {
        self.loaded = false;
        self.poll()
    }

    pub fn poll(&mut self) -> bool {
        if self.enabled && !self.loaded {
            while self.rx.try_recv().is_ok() {}
            let sig = file_signature(&self.path);
            if sig.is_some() {
                self.theme = Self::read_theme(&self.path);
            }
            self.loaded = true;
            self.ensure_watcher(sig);
        }
        let mut changed = false;
        while let Ok(theme) = self.rx.try_recv() {
            if self.enabled {
                self.theme = theme;
                changed = true;
            }
        }
        self.sync_active();
        changed
    }

    pub fn sync_active(&self) {
        if self.enabled {
            set_active_parsed(self.theme.clone());
        } else {
            set_active_parsed(ParsedCss::default());
        }
    }
}

impl Drop for CssWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn parse_css_with_stats(input: &str) -> (CustomTheme, usize) {
    let (parsed, count) = parse_css_full(input);
    (parsed.theme, count)
}

pub fn parse_css_full(input: &str) -> (ParsedCss, usize) {
    let cleaned = strip_comments(input);
    let mut vars: HashMap<String, String> = HashMap::new();
    let mut rules: Vec<(Vec<String>, Vec<(String, String)>)> = Vec::new();

    for (selectors_raw, body_raw) in split_blocks(&cleaned) {
        parse_css_block(selectors_raw, body_raw, &mut vars, &mut rules);
    }

    let mut theme = CustomTheme::default();
    let mut bg_image: Option<String> = None;
    let mut count = 0usize;

    for (selectors, decls) in &rules {
        for (prop, raw_val) in decls {
            let val = resolve_vars(raw_val, &vars, 0);
            if prop.starts_with("--") {
                if apply_var_full(&mut theme, &mut bg_image, prop, &val) {
                    count += 1;
                }
                continue;
            }
            for sel in selectors {
                if apply_selector_prop_full(&mut theme, &mut bg_image, sel, prop, &val) {
                    count += 1;
                }
            }
        }
    }

    (ParsedCss { theme, bg_image }, count)
}

fn parse_css_block(
    selectors_raw: &str,
    body_raw: &str,
    vars: &mut HashMap<String, String>,
    rules: &mut Vec<(Vec<String>, Vec<(String, String)>)>,
) {
    let raw = selectors_raw.trim();
    if raw.starts_with('@') {
        if body_raw.contains('{') {
            for (sel, body) in split_blocks(body_raw) {
                parse_css_block(sel, body, vars, rules);
            }
        }
        return;
    }
    let selectors: Vec<String> = selectors_raw
        .split(',')
        .map(|s| normalize_selector(s))
        .filter(|s| !s.is_empty())
        .collect();
    if selectors.is_empty() {
        return;
    }
    let mut decls = Vec::new();
    for decl in split_declarations(body_raw) {
        if let Some((prop, val)) = decl.split_once(':') {
            let prop = prop.trim().to_ascii_lowercase();
            let val = val.trim().to_string();
            if prop.is_empty() || val.is_empty() {
                continue;
            }
            if prop.starts_with("--") {
                vars.insert(prop.clone(), val.clone());
            }
            decls.push((prop, val));
        }
    }
    if !decls.is_empty() {
        rules.push((selectors, decls));
    }
}

fn strip_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            out.push(b as char);
            if b == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
        } else if i + 1 < bytes.len() && b == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(' ');
        } else {
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn split_blocks(input: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut sel_start = 0usize;
    let mut body_start = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for (idx, ch) in input.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '{' => {
                if depth == 0 {
                    body_start = idx + 1;
                }
                depth += 1;
            }
            '}' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0 {
                        let sel = &input[sel_start..body_start - 1];
                        let body = &input[body_start..idx];
                        out.push((sel, body));
                        sel_start = idx + 1;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn split_declarations(body: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut paren_depth = 0usize;
    let mut start = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for (idx, ch) in body.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            ';' if paren_depth == 0 => {
                out.push(body[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = body[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn normalize_selector(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn resolve_vars(input: &str, vars: &HashMap<String, String>, depth: u8) -> String {
    if depth >= 8 || !input.contains("var(") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find("var(") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 4..];
        if let Some(end) = find_matching_paren(after) {
            let inner = &after[..end];
            let (name, fallback) = split_top_level_comma(inner);
            let key = name.trim().to_ascii_lowercase();
            if let Some(val) = vars.get(&key) {
                out.push_str(&resolve_vars(val, vars, depth + 1));
            } else if let Some(fb) = fallback {
                out.push_str(&resolve_vars(fb.trim(), vars, depth + 1));
            }
            rest = &after[end + 1..];
        } else {
            out.push_str("var(");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn find_matching_paren(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level_comma(s: &str) -> (&str, Option<&str>) {
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return (&s[..idx], Some(&s[idx + 1..])),
            _ => {}
        }
    }
    (s, None)
}

fn hash_url64(s: &str) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    if h == 0 { 1 } else { h }
}

fn parse_css_url(val: &str) -> Option<Option<String>> {
    let trimmed = val.trim();
    if trimmed.eq_ignore_ascii_case("none") {
        return Some(None);
    }
    let lower = trimmed.to_ascii_lowercase();
    let start = lower.find("url(")?;
    let rest = &trimmed[start + 4..];
    let end = find_matching_paren(rest)?;
    let mut inner = rest[..end].trim();
    if (inner.starts_with('"') && inner.ends_with('"') && inner.len() >= 2)
        || (inner.starts_with('\'') && inner.ends_with('\'') && inner.len() >= 2)
    {
        inner = inner[1..inner.len() - 1].trim();
    }
    let inner_lower = inner.to_ascii_lowercase();
    let allowed_http = inner_lower.starts_with("http://") || inner_lower.starts_with("https://");
    let allowed_data = inner_lower.starts_with("data:image/png;base64,")
        || inner_lower.starts_with("data:image/jpeg;base64,")
        || inner_lower.starts_with("data:image/jpg;base64,");
    if !(allowed_http || allowed_data) {
        return None;
    }
    if allowed_data {
        let cleaned: String = inner.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        return Some(Some(cleaned));
    }
    Some(Some(inner.to_string()))
}

fn set_bg_image(t: &mut CustomTheme, bg_image: &mut Option<String>, parsed: Option<String>) {
    match parsed {
        Some(url) => {
            t.bg_image_hash = hash_url64(&url);
            *bg_image = Some(url);
        }
        None => {
            t.bg_image_hash = 0;
            *bg_image = None;
        }
    }
}

fn apply_var_full(t: &mut CustomTheme, bg_image: &mut Option<String>, name: &str, val: &str) -> bool {
    match name {
        "--bg-image" | "--background-image" | "--wallpaper-image" => {
            if let Some(parsed) = parse_css_url(val) {
                set_bg_image(t, bg_image, parsed);
                return true;
            }
            return false;
        }
        "--bg-image-opacity" | "--wallpaper-image-opacity" => {
            if let Some(v) = parse_opacity(val) {
                t.bg_image_opacity = Some(v);
                return true;
            }
            return false;
        }
        "--bg-image-blur" | "--wallpaper-image-blur" => {
            if let Some(v) = parse_px(val) {
                t.bg_image_blur = Some(v.clamp(0.0, 36.0));
                return true;
            }
            return false;
        }
        _ => {}
    }
    apply_var(t, name, val)
}

fn apply_selector_prop_full(
    t: &mut CustomTheme,
    bg_image: &mut Option<String>,
    sel: &str,
    prop: &str,
    val: &str,
) -> bool {
    if matches!(
        sel,
        ":root" | "body" | "html" | ".app" | "window" | ".background" | ".bg" | ".wallpaper"
    ) && matches!(prop, "background" | "background-image")
    {
        if let Some(parsed) = parse_css_url(val) {
            set_bg_image(t, bg_image, parsed);
            return true;
        }
    }
    apply_selector_prop(t, sel, prop, val)
}

fn apply_var(t: &mut CustomTheme, name: &str, val: &str) -> bool {
    match name {
        "--bg-color" | "--background" | "--background-color" => {
            if let Some((top, bottom)) = parse_gradient(val) {
                t.bg_top = Some(top);
                t.bg_bottom = Some(bottom);
                return true;
            }
            if let Some(c) = parse_color(val) {
                t.bg_top = Some(c);
                t.bg_bottom = Some(c);
                return true;
            }
        }
        "--bg-top" | "--background-top" => {
            if let Some(c) = parse_color(val) {
                t.bg_top = Some(c);
                return true;
            }
        }
        "--bg-bottom" | "--background-bottom" => {
            if let Some(c) = parse_color(val) {
                t.bg_bottom = Some(c);
                return true;
            }
        }
        "--bg-glow" | "--glow-color" => {
            if let Some(c) = parse_color(val) {
                t.bg_glow = Some(c);
                return true;
            }
        }
        "--wallpaper-opacity" => {
            if let Some(v) = parse_opacity(val) {
                t.wallpaper_opacity = Some(v);
                return true;
            }
        }
        "--bg-overlay-opacity" => {
            if let Some(v) = parse_opacity(val) {
                t.bg_overlay_opacity = Some(v);
                return true;
            }
        }
        "--accent" | "--accent-color" => {
            if let Some(c) = parse_color(val) {
                t.accent = Some(c);
                return true;
            }
        }
        "--text" | "--text-color" | "--color" => {
            if let Some(c) = parse_color(val) {
                t.text = Some(c);
                return true;
            }
        }
        "--muted" | "--muted-color" | "--text-muted" => {
            if let Some(c) = parse_color(val) {
                t.muted = Some(c);
                return true;
            }
        }
        "--faint" | "--faint-color" => {
            if let Some(c) = parse_color(val) {
                t.faint = Some(c);
                return true;
            }
        }
        "--ink" | "--ink-color" => {
            if let Some(c) = parse_color(val) {
                t.ink = Some(c);
                return true;
            }
        }
        "--button-bg" | "--btn-bg" => {
            if let Some((top, bottom)) = parse_gradient(val) {
                t.button_bg = Some(top);
                t.button_bg_bottom = Some(bottom);
                return true;
            }
            if let Some(c) = parse_color(val) {
                t.button_bg = Some(c);
                t.button_bg_bottom = Some(c);
                return true;
            }
        }
        "--button-bg-bottom" | "--btn-bg-bottom" => {
            if let Some(c) = parse_color(val) {
                t.button_bg_bottom = Some(c);
                return true;
            }
        }
        "--button-hover" | "--button-hover-bg" | "--btn-hover-bg" => {
            if let Some(c) = parse_color(val) {
                t.button_hover_bg = Some(c);
                return true;
            }
        }
        "--button-color" | "--btn-color" => {
            if let Some(c) = parse_color(val) {
                t.button_color = Some(c);
                return true;
            }
        }
        "--button-border" | "--btn-border" => {
            if let Some(c) = parse_color(val) {
                t.button_border = Some(c);
                return true;
            }
        }
        "--button-opacity" | "--btn-opacity" => {
            if let Some(v) = parse_opacity(val) {
                t.button_opacity = Some(v);
                return true;
            }
        }
        "--button-active-bg" | "--btn-active-bg" | "--button-primary-bg" => {
            if let Some((top, bottom)) = parse_gradient(val) {
                t.button_active_bg = Some(top);
                t.button_active_bg_bottom = Some(bottom);
                return true;
            }
            if let Some(c) = parse_color(val) {
                t.button_active_bg = Some(c);
                t.button_active_bg_bottom = Some(c);
                return true;
            }
        }
        "--button-active-bg-bottom" | "--btn-active-bg-bottom" | "--button-primary-bg-bottom" => {
            if let Some(c) = parse_color(val) {
                t.button_active_bg_bottom = Some(c);
                return true;
            }
        }
        "--button-active-color" | "--btn-active-color" | "--button-primary-color" => {
            if let Some(c) = parse_color(val) {
                t.button_active_color = Some(c);
                return true;
            }
        }
        "--play-bg" => {
            if let Some((top, bottom)) = parse_gradient(val) {
                t.play_bg = Some(top);
                t.play_bg_bottom = Some(bottom);
                return true;
            }
            if let Some(c) = parse_color(val) {
                t.play_bg = Some(c);
                t.play_bg_bottom = Some(c);
                return true;
            }
        }
        "--play-bg-bottom" => {
            if let Some(c) = parse_color(val) {
                t.play_bg_bottom = Some(c);
                return true;
            }
        }
        "--play-color" => {
            if let Some(c) = parse_color(val) {
                t.play_color = Some(c);
                return true;
            }
        }
        "--icon-color" => {
            if let Some(c) = parse_color(val) {
                t.icon_color = Some(c);
                return true;
            }
        }
        "--icon-hover-bg" => {
            if let Some(c) = parse_color(val) {
                t.icon_hover_bg = Some(c);
                return true;
            }
        }
        "--panel-bg" => {
            if let Some(c) = parse_color(val) {
                t.panel_bg = Some(c);
                return true;
            }
        }
        "--surface-bg" | "--card-bg" => {
            if let Some((top, bottom)) = parse_gradient(val) {
                t.surface_bg = Some(top);
                t.surface_bg_bottom = Some(bottom);
                return true;
            }
            if let Some(c) = parse_color(val) {
                t.surface_bg = Some(c);
                t.surface_bg_bottom = Some(c);
                return true;
            }
        }
        "--surface-bg-bottom" | "--card-bg-bottom" => {
            if let Some(c) = parse_color(val) {
                t.surface_bg_bottom = Some(c);
                return true;
            }
        }
        "--surface-border" | "--card-border" => {
            if let Some(c) = parse_color(val) {
                t.surface_border = Some(c);
                return true;
            }
        }
        "--surface-opacity" | "--card-opacity" => {
            if let Some(v) = parse_opacity(val) {
                t.surface_opacity = Some(v);
                return true;
            }
        }
        "--glass-tint" => {
            if let Some(v) = parse_opacity(val) {
                t.glass_tint = Some(v);
                return true;
            }
        }
        "--glass-opacity" | "--panel-opacity" => {
            if let Some(v) = parse_opacity(val) {
                t.glass_opacity = Some(v);
                return true;
            }
        }
        "--blur" | "--glass-blur" => {
            if let Some(v) = parse_px(val) {
                t.blur = Some(v);
                return true;
            }
        }
        _ => {}
    }
    false
}

fn apply_selector_prop(t: &mut CustomTheme, sel: &str, prop: &str, val: &str) -> bool {
    match sel {
        ":root" | "body" | "html" | ".app" | "window" | ".background" | ".bg" => match prop {
            "background" | "background-color" | "background-image" => {
                if let Some((top, bottom)) = parse_gradient(val) {
                    t.bg_top = Some(top);
                    t.bg_bottom = Some(bottom);
                    return true;
                }
                if let Some(c) = parse_color(val) {
                    t.bg_top = Some(c);
                    t.bg_bottom = Some(c);
                    return true;
                }
            }
            "color" if sel != ".background" && sel != ".bg" => {
                if let Some(c) = parse_color(val) {
                    t.text = Some(c);
                    return true;
                }
            }
            "opacity" if sel == ".background" || sel == ".bg" => {
                if let Some(v) = parse_opacity(val) {
                    t.wallpaper_opacity = Some(v);
                    return true;
                }
            }
            _ => {}
        },
        ".wallpaper" => {
            if prop == "opacity" {
                if let Some(v) = parse_opacity(val) {
                    t.wallpaper_opacity = Some(v);
                    return true;
                }
            }
        }
        "button" | ".button" | ".btn" | ".pill" => match prop {
            "background" | "background-color" | "background-image" => {
                if let Some((top, bottom)) = parse_gradient(val) {
                    t.button_bg = Some(top);
                    t.button_bg_bottom = Some(bottom);
                    return true;
                }
                if let Some(c) = parse_color(val) {
                    t.button_bg = Some(c);
                    t.button_bg_bottom = Some(c);
                    return true;
                }
            }
            "color" => {
                if let Some(c) = parse_color(val) {
                    t.button_color = Some(c);
                    return true;
                }
            }
            "border-color" | "border" => {
                if let Some(c) = extract_border_color(val) {
                    t.button_border = Some(c);
                    return true;
                }
            }
            "opacity" => {
                if let Some(v) = parse_opacity(val) {
                    t.button_opacity = Some(v);
                    return true;
                }
            }
            _ => {}
        },
        "button:hover" | ".button:hover" | ".btn:hover" | ".pill:hover" => {
            if matches!(prop, "background" | "background-color") {
                if let Some(c) = parse_color(val) {
                    t.button_hover_bg = Some(c);
                    return true;
                }
            }
        }
        "button.primary"
        | "button.active"
        | ".button.primary"
        | ".button.active"
        | ".btn.primary"
        | ".btn.active"
        | ".pill.primary"
        | ".pill.active"
        | ".button-primary" => match prop {
            "background" | "background-color" | "background-image" => {
                if let Some((top, bottom)) = parse_gradient(val) {
                    t.button_active_bg = Some(top);
                    t.button_active_bg_bottom = Some(bottom);
                    return true;
                }
                if let Some(c) = parse_color(val) {
                    t.button_active_bg = Some(c);
                    t.button_active_bg_bottom = Some(c);
                    return true;
                }
            }
            "color" => {
                if let Some(c) = parse_color(val) {
                    t.button_active_color = Some(c);
                    return true;
                }
            }
            _ => {}
        },
        ".play" | ".play-button" | "button.play" => match prop {
            "background" | "background-color" | "background-image" => {
                if let Some((top, bottom)) = parse_gradient(val) {
                    t.play_bg = Some(top);
                    t.play_bg_bottom = Some(bottom);
                    return true;
                }
                if let Some(c) = parse_color(val) {
                    t.play_bg = Some(c);
                    t.play_bg_bottom = Some(c);
                    return true;
                }
            }
            "color" => {
                if let Some(c) = parse_color(val) {
                    t.play_color = Some(c);
                    return true;
                }
            }
            _ => {}
        },
        ".icon-button" | ".icon-btn" => {
            if prop == "color" {
                if let Some(c) = parse_color(val) {
                    t.icon_color = Some(c);
                    return true;
                }
            }
        }
        ".icon-button:hover" | ".icon-btn:hover" => {
            if matches!(prop, "background" | "background-color") {
                if let Some(c) = parse_color(val) {
                    t.icon_hover_bg = Some(c);
                    return true;
                }
            }
        }
        ".surface" | ".card" | "surface" | ".setting" => match prop {
            "background" | "background-color" | "background-image" => {
                if let Some((top, bottom)) = parse_gradient(val) {
                    t.surface_bg = Some(top);
                    t.surface_bg_bottom = Some(bottom);
                    return true;
                }
                if let Some(c) = parse_color(val) {
                    t.surface_bg = Some(c);
                    t.surface_bg_bottom = Some(c);
                    return true;
                }
            }
            "border-color" | "border" => {
                if let Some(c) = extract_border_color(val) {
                    t.surface_border = Some(c);
                    return true;
                }
            }
            "opacity" => {
                if let Some(v) = parse_opacity(val) {
                    t.surface_opacity = Some(v);
                    return true;
                }
            }
            _ => {}
        },
        ".glass" | ".panel" | "panel" | ".sidebar" | ".player" => match prop {
            "opacity" => {
                if let Some(v) = parse_opacity(val) {
                    t.glass_opacity = Some(v);
                    return true;
                }
            }
            "backdrop-filter" => {
                if let Some(v) = parse_backdrop_blur(val) {
                    t.blur = Some(v);
                    return true;
                }
            }
            _ => {}
        },
        _ => {}
    }
    false
}

fn color_at_start(s: &str) -> Option<Color> {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    let is_fn = ["rgba(", "rgb(", "hsla(", "hsl("]
        .iter()
        .any(|p| lower.starts_with(p));
    let token = if is_fn {
        let open = s.find('(')?;
        let mut depth = 0usize;
        let mut end = None;
        for (i, ch) in s[open..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        end = Some(open + i + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        &s[..end?]
    } else {
        s.split(|c: char| c.is_whitespace() || c == ',')
            .next()
            .unwrap_or(s)
    };
    parse_color(token)
}

fn extract_border_color(val: &str) -> Option<Color> {
    if let Some(c) = parse_color(val) {
        return Some(c);
    }
    let lower = val.to_ascii_lowercase();
    for prefix in ["rgba(", "rgb(", "hsla(", "hsl("] {
        if let Some(start) = lower.find(prefix) {
            let mut depth = 0usize;
            for (i, ch) in val[start..].char_indices() {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            if let Some(c) = parse_color(&val[start..start + i + 1]) {
                                return Some(c);
                            }
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    for token in val.split_whitespace().rev() {
        if let Some(c) = parse_color(token) {
            return Some(c);
        }
    }
    None
}

fn parse_backdrop_blur(val: &str) -> Option<f32> {
    let lower = val.to_ascii_lowercase();
    let start = lower.find("blur(")?;
    let rest = &lower[start + 5..];
    let end = rest.find(')')?;
    parse_px(&rest[..end])
}

fn parse_px(val: &str) -> Option<f32> {
    let s = val.trim().to_ascii_lowercase();
    let num = s.strip_suffix("px").unwrap_or(&s).trim();
    num.parse::<f32>().ok().filter(|v| v.is_finite())
}

pub fn parse_opacity(val: &str) -> Option<f32> {
    let s = val.trim();
    if let Some(pct) = s.strip_suffix('%') {
        let v = pct.trim().parse::<f32>().ok().filter(|v| v.is_finite())?;
        return Some((v / 100.0).clamp(0.0, 1.0));
    }
    let v = s.parse::<f32>().ok().filter(|v| v.is_finite())?;
    Some(v.clamp(0.0, 1.0))
}

pub fn parse_gradient(val: &str) -> Option<(Color, Color)> {
    let trimmed = val.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("linear-gradient(") || !trimmed.ends_with(')') {
        return None;
    }
    let inner = &trimmed[16..trimmed.len() - 1];
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(inner[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim());

    let colors: Vec<Color> = parts.into_iter().filter_map(color_at_start).collect();

    if colors.len() >= 2 {
        Some((colors[0], *colors.last().unwrap()))
    } else {
        None
    }
}

pub fn parse_color(val: &str) -> Option<Color> {
    let s = val.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("rgba(").and_then(|v| v.strip_suffix(')')) {
        return parse_rgb_fn(inner);
    }
    if let Some(inner) = lower.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        return parse_rgb_fn(inner);
    }
    if let Some(inner) = lower.strip_prefix("hsla(").and_then(|v| v.strip_suffix(')')) {
        return parse_hsl_fn(inner);
    }
    if let Some(inner) = lower.strip_prefix("hsl(").and_then(|v| v.strip_suffix(')')) {
        return parse_hsl_fn(inner);
    }
    named_color(&lower)
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    let bytes = hex.as_bytes();
    let nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let byte = |hi: u8, lo: u8| -> Option<f32> {
        Some(((nibble(hi)? << 4) | nibble(lo)?) as f32 / 255.0)
    };
    match bytes.len() {
        3 => Some(Color::rgb(
            byte(bytes[0], bytes[0])?,
            byte(bytes[1], bytes[1])?,
            byte(bytes[2], bytes[2])?,
        )),
        4 => Some(Color::rgba(
            byte(bytes[0], bytes[0])?,
            byte(bytes[1], bytes[1])?,
            byte(bytes[2], bytes[2])?,
            byte(bytes[3], bytes[3])?,
        )),
        6 => Some(Color::rgb(
            byte(bytes[0], bytes[1])?,
            byte(bytes[2], bytes[3])?,
            byte(bytes[4], bytes[5])?,
        )),
        8 => Some(Color::rgba(
            byte(bytes[0], bytes[1])?,
            byte(bytes[2], bytes[3])?,
            byte(bytes[4], bytes[5])?,
            byte(bytes[6], bytes[7])?,
        )),
        _ => None,
    }
}

fn parse_rgb_channel(s: &str) -> Option<f32> {
    let s = s.trim();
    if let Some(pct) = s.strip_suffix('%') {
        let v = pct.trim().parse::<f32>().ok().filter(|v| v.is_finite())?;
        Some((v / 100.0).clamp(0.0, 1.0))
    } else {
        let v = s.parse::<f32>().ok().filter(|v| v.is_finite())?;
        Some((v / 255.0).clamp(0.0, 1.0))
    }
}

fn parse_rgb_fn(inner: &str) -> Option<Color> {
    let (rgb_part, slash_alpha) = if let Some((left, right)) = inner.split_once('/') {
        (left, Some(parse_opacity(right)?))
    } else {
        (inner, None)
    };
    let parts: Vec<&str> = if rgb_part.contains(',') {
        rgb_part.split(',').map(str::trim).collect()
    } else {
        rgb_part.split_whitespace().collect()
    };
    if parts.len() < 3 {
        return None;
    }
    let r = parse_rgb_channel(parts[0])?;
    let g = parse_rgb_channel(parts[1])?;
    let b = parse_rgb_channel(parts[2])?;
    let a = if let Some(a) = slash_alpha {
        a
    } else if parts.len() >= 4 {
        parse_opacity(parts[3])?
    } else {
        1.0
    };
    Some(Color::rgba(r, g, b, a))
}

fn parse_hsl_fn(inner: &str) -> Option<Color> {
    let (hsl_part, slash_alpha) = if let Some((left, right)) = inner.split_once('/') {
        (left, Some(parse_opacity(right)?))
    } else {
        (inner, None)
    };
    let parts: Vec<&str> = if hsl_part.contains(',') {
        hsl_part.split(',').map(str::trim).collect()
    } else {
        hsl_part.split_whitespace().collect()
    };
    if parts.len() < 3 {
        return None;
    }
    let h_str = parts[0]
        .trim_end_matches("deg")
        .trim();
    let h = h_str
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())?
        .rem_euclid(360.0)
        / 360.0;
    let s = parse_opacity(parts[1])?;
    let l = parse_opacity(parts[2])?;
    let a = if let Some(a) = slash_alpha {
        a
    } else if parts.len() >= 4 {
        parse_opacity(parts[3])?
    } else {
        1.0
    };
    let (r, g, b) = hsl_to_rgb(h, s, l);
    Some(Color::rgba(r, g, b, a))
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s <= 0.0 {
        return (l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue_to_rgb = |t: f32| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        hue_to_rgb(h + 1.0 / 3.0),
        hue_to_rgb(h),
        hue_to_rgb(h - 1.0 / 3.0),
    )
}

fn named_color(name: &str) -> Option<Color> {
    Some(match name {
        "transparent" => Color::TRANSPARENT,
        "black" => Color::BLACK,
        "white" => Color::WHITE,
        "red" => Color::hex(0xff0000),
        "green" => Color::hex(0x008000),
        "lime" => Color::hex(0x00ff00),
        "blue" => Color::hex(0x0000ff),
        "yellow" => Color::hex(0xffff00),
        "cyan" | "aqua" => Color::hex(0x00ffff),
        "magenta" | "fuchsia" => Color::hex(0xff00ff),
        "purple" => Color::hex(0x800080),
        "pink" => Color::hex(0xffc0cb),
        "orange" => Color::hex(0xffa500),
        "gray" | "grey" => Color::hex(0x808080),
        "silver" => Color::hex(0xc0c0c0),
        "navy" => Color::hex(0x000080),
        "teal" => Color::hex(0x008080),
        "indigo" => Color::hex(0x4b0082),
        "violet" => Color::hex(0xee82ee),
        "maroon" => Color::hex(0x800000),
        "olive" => Color::hex(0x808000),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes tests that read or write the process-wide active theme.
    static ACTIVE_THEME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.02
    }

    #[test]
    fn parses_hex_rgb_hsl_and_named_colors() {
        assert_eq!(parse_color("#ff0000"), Some(Color::rgb(1.0, 0.0, 0.0)));
        assert_eq!(parse_color("#0f0"), Some(Color::rgb(0.0, 1.0, 0.0)));
        let c4 = parse_color("#f008").unwrap();
        assert!(approx(c4.r, 1.0) && approx(c4.a, 0x88 as f32 / 255.0));
        let c8 = parse_color("#11223380").unwrap();
        assert!(approx(c8.a, 0x80 as f32 / 255.0));

        let rgba = parse_color("rgba(10, 20, 30, 0.5)").unwrap();
        assert!(approx(rgba.r, 10.0 / 255.0) && approx(rgba.a, 0.5));

        let space_rgb = parse_color("rgb(255 128 0 / 75%)").unwrap();
        assert!(approx(space_rgb.r, 1.0) && approx(space_rgb.b, 0.0) && approx(space_rgb.a, 0.75));

        let hsl = parse_color("hsl(120, 100%, 50%)").unwrap();
        assert!(approx(hsl.r, 0.0) && approx(hsl.g, 1.0) && approx(hsl.b, 0.0));

        assert_eq!(parse_color("transparent"), Some(Color::TRANSPARENT));
        assert_eq!(parse_color("white"), Some(Color::WHITE));
    }

    #[test]
    fn parses_variables_gradients_buttons_and_opacity() {
        let css = r#"
            /* Theme variables */
            :root {
                --my-accent: #cba6f7;
                --bg-glow: rgba(203, 166, 247, 0.4);
                --accent: var(--my-accent);
                --wallpaper-opacity: 30%;
            }
            body {
                background: linear-gradient(180deg, #181825, #11111b);
                color: #cdd6f4;
            }
            button {
                background-color: rgba(49, 50, 68, 0.8);
                color: #ffffff;
                border-color: 1px solid #45475a;
                opacity: 0.9;
            }
            button:hover {
                background-color: var(--missing, #585b70);
            }
            button.primary {
                background-color: var(--my-accent);
                color: #11111b;
            }
            .glass {
                opacity: 0.45;
                backdrop-filter: blur(20px);
            }
            .surface {
                opacity: 0.75;
            }
        "#;
        let (theme, count) = parse_css_with_stats(css);
        assert!(count >= 10);
        assert_eq!(theme.accent, Some(Color::hex(0xcba6f7)));
        assert_eq!(theme.bg_top, Some(Color::hex(0x181825)));
        assert_eq!(theme.bg_bottom, Some(Color::hex(0x11111b)));
        assert_eq!(theme.text, Some(Color::hex(0xcdd6f4)));
        assert_eq!(theme.wallpaper_opacity, Some(0.3));
        assert_eq!(theme.button_color, Some(Color::WHITE));
        assert_eq!(theme.button_border, Some(Color::hex(0x45475a)));
        assert_eq!(theme.button_opacity, Some(0.9));
        assert_eq!(theme.button_hover_bg, Some(Color::hex(0x585b70)));
        assert_eq!(theme.button_active_bg, Some(Color::hex(0xcba6f7)));
        assert_eq!(theme.button_active_color, Some(Color::hex(0x11111b)));
        assert_eq!(theme.glass_opacity, Some(0.45));
        assert_eq!(theme.blur, Some(20.0));
        assert_eq!(theme.surface_opacity, Some(0.75));
    }

    #[test]
    fn missing_file_is_lazy_until_opened() {
        let _active = ACTIVE_THEME_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "rustify-css-lazy-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("custom.css");
        let mut watcher = CssWatcher::new(path.clone());
        assert!(!watcher.enabled);
        assert!(!watcher.watch_enabled.load(Ordering::Relaxed));
        assert!(!watcher.poll());
        assert!(!watcher.started && !watcher.loaded);
        assert!(!dir.exists());
        watcher.set_enabled(true);
        watcher.poll();
        assert!(!path.exists());
        assert_eq!(active(), CustomTheme::default());
        ensure_template(&path);
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hot_reloads_on_file_change() {
        let _active = ACTIVE_THEME_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "rustify-css-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("custom.css");
        std::fs::write(&path, "body { background-color: #101010; }").unwrap();

        let mut watcher = CssWatcher::new(path.clone());
        assert!(!watcher.poll());
        assert_eq!(active(), CustomTheme::default());
        watcher.set_enabled(true);
        watcher.poll();
        assert_eq!(active().bg_top, Some(Color::hex(0x101010)));

        let tmp = dir.join("custom.css.tmp");
        std::fs::write(&tmp, "body { background-color: #203040; } button { opacity: 0.6; }")
            .unwrap();
        std::fs::rename(&tmp, &path).unwrap();

        let mut reloaded = false;
        for _ in 0..40 {
            watcher.poll();
            if active().bg_top == Some(Color::hex(0x203040)) {
                reloaded = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(reloaded, "expected CssWatcher to hot-reload modified CSS");
        assert_eq!(active().bg_top, Some(Color::hex(0x203040)));
        assert_eq!(active().button_opacity, Some(0.6));

        watcher.set_enabled(false);
        assert_eq!(active(), CustomTheme::default());

        drop(watcher);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imports_valid_theme_and_rejects_empty_or_invalid() {
        let dir = std::env::temp_dir().join(format!(
            "westfy-css-import-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let src_ok = dir.join("neon.css");
        let src_bad = dir.join("empty.css");
        let dest = dir.join("custom.css");

        std::fs::write(
            &src_ok,
            "/* @westfy-name: Cyberpunk Neon */\n:root { --accent: #ff2a85; --bg-top: #0c0618; --blur: 24px; }",
        )
        .unwrap();
        std::fs::write(&src_bad, "/* no recognized tokens */\n.unknown { foo: bar; }").unwrap();

        assert!(import_css_file_to(&src_bad, &dest).is_err());
        assert!(!dest.exists());

        let name = import_css_file_to(&src_ok, &dest).unwrap();
        assert_eq!(name.as_deref(), Some("Cyberpunk Neon"));
        assert!(dest.is_file());
        let (parsed, count) = parse_css_with_stats(&std::fs::read_to_string(&dest).unwrap());
        assert!(count >= 3);
        assert_eq!(parsed.accent, Some(Color::hex(0xff2a85)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_bg_image_url_and_data_uri() {
        let css = r#"
            :root {
                --bg-image: url("http://127.0.0.1:3131/uploads/aurora.png");
                --bg-image-opacity: 0.82;
                --bg-image-blur: 14px;
            }
        "#;
        let (parsed, count) = parse_css_full(css);
        assert_eq!(count, 3);
        assert_ne!(parsed.theme.bg_image_hash, 0);
        assert_eq!(
            parsed.bg_image.as_deref(),
            Some("http://127.0.0.1:3131/uploads/aurora.png")
        );
        assert_eq!(parsed.theme.bg_image_opacity, Some(0.82));
        assert_eq!(parsed.theme.bg_image_blur, Some(14.0));

        let data_css = r#"
            body {
                background-image: url("data:image/png;base64,iVBORw0KGgo=");
            }
        "#;
        let (parsed_data, count_data) = parse_css_full(data_css);
        assert_eq!(count_data, 1);
        assert_eq!(
            parsed_data.bg_image.as_deref(),
            Some("data:image/png;base64,iVBORw0KGgo=")
        );

        let unsafe_css = r#"
            :root {
                --bg-image: url("javascript:alert(1)");
                --bg-image: url("file:///C:/secret.png");
            }
        "#;
        let (parsed_bad, count_bad) = parse_css_full(unsafe_css);
        assert_eq!(count_bad, 0);
        assert_eq!(parsed_bad.theme.bg_image_hash, 0);
        assert!(parsed_bad.bg_image.is_none());
    }
}
