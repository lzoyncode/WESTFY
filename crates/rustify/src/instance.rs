//! One running player per desktop session. A second launch brings the open
//! window forward instead of creating another copy.
use std::time::{Duration, Instant};

/// Installed copies are called `WESTFY.exe`, downloaded ones carry the version
/// and platform in their name.
#[cfg(any(windows, test))]
fn player_file(path: &std::path::Path) -> bool {
    let name = path.to_string_lossy().to_ascii_lowercase();
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    name.strip_suffix(".exe")
        .and_then(|name| name.strip_prefix("westfy"))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', ' ', '(', '_', '.']))
        && !name.starts_with("westfy-cli")
        && !name.starts_with("rustify-cli")
}

#[cfg(windows)]
pub use imp::close_running;
pub use imp::Guard;

pub enum Start {
    First(Guard),
    Existing,
}

pub fn acquire(handoff: bool, background: bool) -> Start {
    let deadline = Instant::now() + Duration::from_secs(if handoff { 15 } else { 4 });
    let mut last_focus = None;
    loop {
        if let Some(guard) = imp::try_acquire() {
            return Start::First(guard);
        }
        if background {
            return Start::Existing;
        }
        if !handoff
            && last_focus.is_none_or(|at: Instant| at.elapsed() >= Duration::from_millis(250))
        {
            last_focus = Some(Instant::now());
            if imp::focus_existing() {
                return Start::Existing;
            }
        }
        if Instant::now() >= deadline {
            return Start::Existing;
        }
        std::thread::sleep(Duration::from_millis(45));
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::{
        ffi::OsString,
        path::{Path, PathBuf},
    };
    use windows::{
        core::{BOOL, HSTRING, PWSTR},
        Win32::{
            Foundation::{
                CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM,
                WAIT_TIMEOUT, WPARAM,
            },
            System::Threading::{
                AttachThreadInput, CreateMutexW, GetCurrentThreadId, OpenProcess,
                QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
                PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
                PROCESS_TERMINATE,
            },
            UI::WindowsAndMessaging::{
                BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowTextW,
                GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW,
                SetForegroundWindow, ShowWindow, SwitchToThisWindow, SW_RESTORE, SW_SHOW, WM_CLOSE,
            },
        },
    };

    const MUTEX: &str = "Local\\WESTFY.Player.v1";

    pub struct Guard(Option<HANDLE>);

    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(handle) = self.0.take() {
                unsafe {
                    let _ = CloseHandle(handle);
                }
            }
        }
    }

    pub fn try_acquire() -> Option<Guard> {
        let name = HSTRING::from(MUTEX);
        unsafe {
            match CreateMutexW(None, false, &name) {
                Ok(handle) => {
                    if GetLastError() == ERROR_ALREADY_EXISTS {
                        let _ = CloseHandle(handle);
                        None
                    } else {
                        Some(Guard(Some(handle)))
                    }
                }
                Err(_) => Some(Guard(None)),
            }
        }
    }

    struct Search {
        visible: bool,
        found: Vec<HWND>,
    }

    /// Whether a program is a copy of Rustify. A window title is not enough: a
    /// folder or a web page called "Rustify" has the same one.
    fn is_player(pid: u32) -> bool {
        // A portable copy may have been given any name, but starts from the same file.
        let same = |path: &Path| {
            std::env::current_exe().is_ok_and(|own| normalized(&own) == normalized(path))
        };
        pid == std::process::id()
            || process_path(pid).is_some_and(|path| super::player_file(&path) || same(&path))
    }

    unsafe extern "system" fn collect(hwnd: HWND, lp: LPARAM) -> BOOL {
        let search = &mut *(lp.0 as *mut Search);
        if search.visible && !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut text = [0u16; 64];
        let len = GetWindowTextW(hwnd, &mut text);
        if len > 0
            && String::from_utf16_lossy(&text[..len as usize]) == "WESTFY"
            && is_player(window_pid(hwnd))
            && !search.found.contains(&hwnd)
        {
            search.found.push(hwnd);
        }
        BOOL(1)
    }

    fn player_windows(visible: bool) -> Vec<HWND> {
        let mut search = Search {
            visible,
            found: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(
                Some(collect),
                LPARAM((&mut search as *mut Search).cast::<std::ffi::c_void>() as isize),
            );
        }
        search.found
    }

    fn window_pid(hwnd: HWND) -> u32 {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        pid
    }

    pub fn focus_existing() -> bool {
        player_windows(false).into_iter().any(bring_to_front)
    }

    fn bring_to_front(hwnd: HWND) -> bool {
        unsafe {
            // Only the open copy can bring its window back from the tray. If we show
            // it from here, winit still counts it as hidden and hides it again on the
            // next change of the window state.
            if !IsWindowVisible(hwnd).as_bool() && crate::tray::request_show(hwnd.0 as isize) {
                // Shown by the open copy.
            } else if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let foreground = GetForegroundWindow();
            let current = GetCurrentThreadId();
            let foreground_thread = if foreground.0.is_null() {
                0
            } else {
                GetWindowThreadProcessId(foreground, None)
            };
            let attached = foreground_thread != 0
                && foreground_thread != current
                && AttachThreadInput(current, foreground_thread, true).as_bool();
            let _ = BringWindowToTop(hwnd);
            let raised = SetForegroundWindow(hwnd).as_bool();
            if attached {
                let _ = AttachThreadInput(current, foreground_thread, false);
            }
            if !raised {
                SwitchToThisWindow(hwnd, true);
            }
            raised || GetForegroundWindow() == hwnd
        }
    }

    fn process_path(pid: u32) -> Option<PathBuf> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let mut buffer = [0u16; 32768];
        let mut len = buffer.len() as u32;
        let result = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut len,
            )
        };
        unsafe {
            let _ = CloseHandle(handle);
        }
        result.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(
            &buffer[..len as usize],
        )))
    }

    fn normalized(path: &Path) -> String {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut text: OsString = path.into_os_string();
        let value = text.to_string_lossy();
        let value = value.strip_prefix(r"\\?\").unwrap_or(&value).to_string();
        text = OsString::from(value);
        text.to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase()
    }

    /// Closes running Rustify windows gracefully so they save playback first.
    /// `target` limits the gesture to processes started from that executable.
    pub fn close_running(target: Option<&Path>) -> Result<usize, String> {
        let windows = player_windows(false);
        let own = std::process::id();
        let mut selected: Vec<u32> = Vec::new();
        for &hwnd in &windows {
            let pid = window_pid(hwnd);
            if pid == 0 || pid == own || selected.contains(&pid) {
                continue;
            }
            if let Some(target) = target {
                if !process_path(pid).is_some_and(|path| normalized(&path) == normalized(target)) {
                    continue;
                }
            }
            selected.push(pid);
        }
        if selected.is_empty() {
            return Ok(0);
        }
        let mut processes = Vec::new();
        for &pid in &selected {
            if let Ok(handle) = unsafe {
                OpenProcess(
                    PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    pid,
                )
            } {
                processes.push((pid, handle));
            }
        }
        for &hwnd in &windows {
            if selected.contains(&window_pid(hwnd)) {
                crate::tray::request_quit(hwnd.0 as isize);
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
        let alive = |handle: HANDLE| unsafe { WaitForSingleObject(handle, 0) == WAIT_TIMEOUT };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if processes.iter().all(|(_, handle)| !alive(*handle)) {
                break;
            }
            if Instant::now() >= deadline {
                for (_, handle) in &processes {
                    if alive(*handle) {
                        unsafe {
                            let _ = TerminateProcess(*handle, 1);
                        }
                    }
                }
                let until = Instant::now() + Duration::from_secs(2);
                while Instant::now() < until && processes.iter().any(|(_, handle)| alive(*handle)) {
                    std::thread::sleep(Duration::from_millis(30));
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let failed = processes.iter().any(|(_, handle)| alive(*handle))
            || player_windows(false)
                .into_iter()
                .any(|hwnd| selected.contains(&window_pid(hwnd)));
        for (_, handle) in processes {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
        if failed {
            Err(crate::i18n::tr("Couldn’t close the open WESTFY window.").into())
        } else {
            Ok(selected.len())
        }
    }
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::{
        fs::{File, OpenOptions, TryLockError},
        path::PathBuf,
        process::Command,
    };

    pub struct Guard {
        _file: Option<File>,
    }

    fn lock_path() -> PathBuf {
        crate::user_data::data_dir().join("instance.lock")
    }

    pub fn try_acquire() -> Option<Guard> {
        let path = lock_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let file = match OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(e) => {
                // Without the file nobody can hold the lock. Starting beats
                // waiting for a player that may not exist and then giving up.
                eprintln!("cannot open {}: {e}", path.display());
                return Some(Guard { _file: None });
            }
        };
        match file.try_lock() {
            Ok(()) | Err(TryLockError::Error(_)) => Some(Guard { _file: Some(file) }),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    pub fn focus_existing() -> bool {
        #[cfg(target_os = "macos")]
        {
            return Command::new("osascript")
                .args(["-e", r#"tell application "WESTFY" to activate"#])
                .output()
                .is_ok_and(|out| out.status.success());
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            #[cfg(target_os = "linux")]
            if crate::tray::raise_running() {
                return true;
            }
            for (bin, args) in [
                ("wmctrl", vec!["-a", "WESTFY"]),
                (
                    "xdotool",
                    vec![
                        "search",
                        "--onlyvisible",
                        "--name",
                        "^WESTFY$",
                        "windowactivate",
                        "--sync",
                    ],
                ),
            ] {
                if Command::new(bin)
                    .args(args)
                    .output()
                    .is_ok_and(|out| out.status.success())
                {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    use super::*;

    pub struct Guard;

    pub fn try_acquire() -> Option<Guard> {
        Some(Guard)
    }

    pub fn focus_existing() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::player_file;
    use std::path::Path;

    #[test]
    fn only_westfy_programs_count_as_the_player() {
        for path in [
            r"C:\Users\a\AppData\Local\Programs\WESTFY\WESTFY.exe",
            r"C:\Users\a\Downloads\WESTFY-0.1.0-windows-x86_64.exe",
            r"C:\Users\a\Downloads\westfy-0.1.0-windows-x86_64 (1).exe",
        ] {
            assert!(player_file(Path::new(path)), "{path}");
        }
        for path in [
            r"C:\Windows\explorer.exe",
            r"C:\Program Files\WESTFY\chrome.exe",
            r"C:\tools\westfy-cli.exe",
            r"C:\tools\rustify-cli.exe",
            r"C:\tools\westfying.exe",
            r"C:\tools\WESTFY",
        ] {
            assert!(!player_file(Path::new(path)), "{path}");
        }
    }
}
