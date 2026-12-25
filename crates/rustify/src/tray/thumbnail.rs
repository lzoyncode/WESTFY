//! Playback buttons under the Windows taskbar thumbnail. All calls run on the window thread.
use super::Command;
use crate::i18n::tr;
use rust_glass::Icon;
use std::cell::Cell;
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::{HWND, WPARAM},
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::{
            Shell::{
                ITaskbarList3, TaskbarList, THBF_ENABLED, THBF_HIDDEN, THBN_CLICKED, THB_FLAGS,
                THB_ICON, THB_TOOLTIP, THUMBBUTTON,
            },
            WindowsAndMessaging::{CreateIcon, DestroyIcon, RegisterWindowMessageW, HICON},
        },
    },
};

const PREVIOUS: u32 = 1;
const TOGGLE: u32 = 2;
const NEXT: u32 = 3;

thread_local! {
    static READY: Cell<Option<HWND>> = const { Cell::new(None) };
    // None until a player session is available, and again after sign-out.
    static PLAYING: Cell<Option<bool>> = const { Cell::new(None) };
}

pub fn register() -> u32 {
    unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) }
}

pub fn command(wp: WPARAM) -> Option<Command> {
    if wp.0 >> 16 != THBN_CLICKED as usize {
        return None;
    }
    match wp.0 as u32 & 0xffff {
        PREVIOUS => Some(Command::Previous),
        TOGGLE => Some(Command::Toggle),
        NEXT => Some(Command::Next),
        _ => None,
    }
}

struct Glyph(HICON);

impl Glyph {
    fn new(icon: Icon) -> Result<Self> {
        // A 32-bit icon with a dark edge stays legible on both light and dark thumbnails.
        const N: usize = 32;
        let (mask, ..) = icon.rasterize(N as u32);
        let mut pixels = [[0u8; 4]; N * N];
        for y in 1..N - 1 {
            for x in 1..N - 1 {
                let i = y * N + x;
                let a = mask[i];
                let edge = mask[i - 1]
                    .max(mask[i + 1])
                    .max(mask[i - N])
                    .max(mask[i + N]);
                pixels[i] = [a, a, a, a.max(edge)];
            }
        }
        let and_mask = [0u8; N * N / 8];
        // CreateIcon copies both buffers. Rows of the monochrome mask are DWORD aligned.
        unsafe {
            CreateIcon(
                None,
                N as i32,
                N as i32,
                1,
                32,
                and_mask.as_ptr(),
                pixels.as_ptr().cast(),
            )
            .map(Self)
        }
    }
}

impl Drop for Glyph {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

fn button(id: u32, icon: &Glyph, tip: &str, enabled: bool) -> THUMBBUTTON {
    let mut button = THUMBBUTTON {
        dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
        iId: id,
        hIcon: icon.0,
        dwFlags: if enabled { THBF_ENABLED } else { THBF_HIDDEN },
        ..Default::default()
    };
    for (dst, unit) in button.szTip.iter_mut().take(259).zip(tip.encode_utf16()) {
        *dst = unit;
    }
    button
}

fn publish(window: HWND, add: bool) -> Result<()> {
    let playing = PLAYING.get();
    let enabled = playing.is_some();
    let (glyph, label) = if playing == Some(true) {
        (Icon::Pause, tr("Pause"))
    } else {
        (Icon::Play, tr("Play"))
    };
    let previous = Glyph::new(Icon::Backward)?;
    let toggle = Glyph::new(glyph)?;
    let next = Glyph::new(Icon::Forward)?;
    let buttons = [
        button(PREVIOUS, &previous, tr("Previous track"), enabled),
        button(TOGGLE, &toggle, label, enabled),
        button(NEXT, &next, tr("Next track"), enabled),
    ];
    // winit initializes OLE on the window thread. Explorer copies the icons during the call.
    unsafe {
        let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        taskbar.HrInit()?;
        if add && taskbar.ThumbBarAddButtons(window, &buttons).is_ok() {
            return Ok(());
        }
        taskbar.ThumbBarUpdateButtons(window, &buttons)
    }
}

pub fn created(window: HWND) {
    // Explorer may recreate the taskbar button when the window returns from the tray.
    READY.set(Some(window));
    let _ = publish(window, true);
}

pub fn refresh() {
    if let Some(window) = READY.get() {
        let _ = publish(window, false);
    }
}

pub fn status(playing: Option<bool>) {
    if PLAYING.replace(playing) != playing {
        refresh();
    }
}

pub fn reset() {
    READY.set(None);
    PLAYING.set(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_have_native_icons_and_terminated_tooltips() -> Result<()> {
        for glyph in [Icon::Backward, Icon::Play, Icon::Pause, Icon::Forward] {
            let icon = Glyph::new(glyph)?;
            let shown = button(TOGGLE, &icon, "Пауза", true);
            assert!(!shown.hIcon.0.is_null());
            assert_eq!(shown.dwFlags, THBF_ENABLED);
            assert_eq!(String::from_utf16_lossy(&shown.szTip[..5]), "Пауза");
            assert_eq!(shown.szTip[5], 0);
            let hidden = button(TOGGLE, &icon, &"x".repeat(300), false);
            assert_eq!(hidden.dwFlags, THBF_HIDDEN);
            assert_eq!(hidden.szTip[259], 0);
        }
        Ok(())
    }

    #[test]
    fn only_thumbnail_clicks_dispatch_playback_commands() {
        let click = |id| command(WPARAM(((THBN_CLICKED << 16) | id) as usize));
        assert_eq!(click(PREVIOUS), Some(Command::Previous));
        assert_eq!(click(TOGGLE), Some(Command::Toggle));
        assert_eq!(click(NEXT), Some(Command::Next));
        assert_eq!(click(99), None);
        assert_eq!(command(WPARAM(TOGGLE as usize)), None);
    }
}
