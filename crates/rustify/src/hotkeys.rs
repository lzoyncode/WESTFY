//! Shortcuts that work while another window has the focus. Windows only.
use rust_glass::context::Waker;
use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hotkey {
    Toggle,
    Next,
    Previous,
    Louder,
    Quieter,
}

pub struct Hotkeys {
    pressed: Receiver<Hotkey>,
    /// Combinations another program has taken.
    pub taken: Vec<&'static str>,
    _listener: imp::Listener,
}

impl Hotkeys {
    /// Takes the combinations until it is dropped.
    pub fn start(waker: Option<Waker>) -> Option<Self> {
        let (listener, pressed, taken) = imp::start(waker)?;
        Some(Self { pressed, taken, _listener: listener })
    }

    pub fn next(&self) -> Option<Hotkey> {
        self.pressed.try_recv().ok()
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub struct Listener;

    pub fn start(_: Option<Waker>) -> Option<(Listener, Receiver<Hotkey>, Vec<&'static str>)> {
        None
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::mpsc::channel;
    use std::thread::JoinHandle;
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VIRTUAL_KEY, VK_DOWN, VK_LEFT, VK_RIGHT, VK_SPACE, VK_UP},
            WindowsAndMessaging::{GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_QUIT},
        },
    };

    const KEYS: [(Hotkey, VIRTUAL_KEY, &str); 5] = [
        (Hotkey::Toggle, VK_SPACE, "Ctrl+Alt+Shift+Space"),
        (Hotkey::Next, VK_RIGHT, "Ctrl+Alt+Shift+→"),
        (Hotkey::Previous, VK_LEFT, "Ctrl+Alt+Shift+←"),
        (Hotkey::Louder, VK_UP, "Ctrl+Alt+Shift+↑"),
        (Hotkey::Quieter, VK_DOWN, "Ctrl+Alt+Shift+↓"),
    ];

    pub struct Listener {
        thread: u32,
        join: Option<JoinHandle<()>>,
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let told = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
            // Waits, so that the combinations are free when they are asked for again.
            if let (Ok(()), Some(join)) = (told, self.join.take()) {
                let _ = join.join();
            }
        }
    }

    /// Hotkeys come as messages to the thread that registered them, so they get one of their own.
    pub fn start(waker: Option<Waker>) -> Option<(Listener, Receiver<Hotkey>, Vec<&'static str>)> {
        let (tx, pressed) = channel();
        let (ready_tx, ready) = channel();
        let join = std::thread::Builder::new()
            .name("hotkeys".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                // Makes the message queue, which has to be there before anyone posts to it.
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let mut taken = Vec::new();
                for (id, (hotkey, key, name)) in KEYS.iter().enumerate() {
                    let mut mods = MOD_CONTROL | MOD_ALT | MOD_SHIFT;
                    // Volume keeps going while its keys are held.
                    if !matches!(hotkey, Hotkey::Louder | Hotkey::Quieter) {
                        mods |= MOD_NOREPEAT
                    }
                    if RegisterHotKey(None, id as i32, mods, key.0 as u32).is_err() {
                        taken.push(*name)
                    }
                }
                let _ = ready_tx.send((GetCurrentThreadId(), taken));
                // 0 is WM_QUIT and -1 an error.
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message != WM_HOTKEY {
                        continue;
                    }
                    let Some((hotkey, ..)) = KEYS.get(msg.wParam.0) else { continue };
                    if tx.send(*hotkey).is_err() {
                        break;
                    }
                    if let Some(waker) = &waker {
                        waker.wake()
                    }
                }
                for id in 0..KEYS.len() {
                    let _ = UnregisterHotKey(None, id as i32);
                }
            })
            .ok()?;
        let (thread, taken) = ready.recv().ok()?;
        Some((Listener { thread, join: Some(join) }, pressed, taken))
    }
}
