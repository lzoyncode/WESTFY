//! Discord Rich Presence (raw IPC over `\\.\pipe\discord-ipc-N` on Windows,
//! Unix domain sockets on Linux/macOS).
//!
//! Every install uses the built-in public application id [`DEFAULT_CLIENT_ID`] (`WESTFY`),
//! or an optional override via `WESTFY_DISCORD_CLIENT_ID` / Settings /
//! `%LOCALAPPDATA%\WESTFY\discord_client_id.txt`.

use crate::{catalog::Track, user_data::data_dir};
use serde_json::{json, Value};
use std::fs;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default)]
pub struct DiscordActivity {
    pub details: String,
    pub state: String,
    pub start_timestamp: Option<u64>,
    pub end_timestamp: Option<u64>,
    cover: Option<String>,
    link: Option<String>,
    album: Option<String>,
    button_label: Option<String>,
}

impl DiscordActivity {
    pub fn now(details: impl Into<String>, state: impl Into<String>) -> Self {
        Self {
            details: details.into(),
            state: state.into(),
            start_timestamp: Some(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            ),
            ..Self::default()
        }
    }

    pub fn with_download_button(mut self, enabled: bool, label: impl Into<String>) -> Self {
        self.button_label = if enabled {
            let text = label.into();
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        } else {
            None
        };
        self
    }

    /// Builds an activity for a track/position; the timer is adjusted by the
    /// current playback position so Discord shows the right elapsed time.
    pub fn for_track(track: &Track, position_ms: u64, duration_ms: u64) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let start = now.saturating_sub(position_ms / 1000);
        let end_timestamp = (duration_ms > position_ms)
            .then(|| start.saturating_add(duration_ms / 1000));
        let link = public_link(&track.uri);
        let cover = link
            .as_ref()
            .and_then(|_| track.art.pick(512))
            .filter(|url| {
                url.strip_prefix("https://i.scdn.co/image/")
                    .is_some_and(|id| {
                        !id.is_empty()
                            && id.len() <= 128
                            && id.bytes().all(|c| c.is_ascii_alphanumeric())
                    })
            });
        let album = track
            .album
            .as_ref()
            .map(|a| a.name.trim().to_owned())
            .filter(|s| !s.is_empty());
        Self {
            details: track.title.clone(),
            state: track.artist_names.trim().to_owned(),
            start_timestamp: Some(start),
            end_timestamp,
            cover,
            link,
            album,
            button_label: Some("WESTFY".into()),
        }
    }
}

// Never turn local paths, private playlist URIs or DJ requests into public links.
fn public_link(uri: &str) -> Option<String> {
    let (kind, id) = uri.strip_prefix("spotify:")?.split_once(':')?;
    if matches!(kind, "track" | "episode")
        && id.len() == 22
        && id.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        Some(format!("https://open.spotify.com/{kind}/{id}"))
    } else {
        None
    }
}

#[derive(Clone)]
pub struct DiscordPresence {
    tx: Sender<Option<DiscordActivity>>,
    connected: Arc<AtomicBool>,
}

impl DiscordPresence {
    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn set(&self, activity: DiscordActivity) {
        let _ = self.tx.send(Some(activity));
    }

    pub fn clear(&self) {
        let _ = self.tx.send(None);
    }
}

/// Public WESTFY application registered for desktop Rich Presence.
pub const DEFAULT_CLIENT_ID: &str = "1586149807959834818";
pub const WESTFY_LOGO_URL: &str =
    "https://raw.githubusercontent.com/lzoyncode/WESTFY/main/assets/westfy_logo.png";
pub const RELEASE_URL: &str = "https://github.com/lzoyncode/WESTFY/releases/latest";

fn client_id_file() -> std::path::PathBuf {
    data_dir().join("discord_client_id.txt")
}

pub fn save_client_id(raw: &str) {
    let trimmed = raw.trim();
    let path = client_id_file();
    if trimmed.is_empty() || trimmed == DEFAULT_CLIENT_ID {
        let _ = fs::remove_file(path);
        return;
    }
    if valid_client_id(trimmed) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, trimmed);
    }
}

pub fn configured_client_id() -> Option<String> {
    if let Ok(id) = std::env::var("WESTFY_DISCORD_CLIENT_ID")
        .or_else(|_| std::env::var("RUSTIFY_DISCORD_CLIENT_ID"))
    {
        let id = id.trim();
        if valid_client_id(id) {
            return Some(id.to_string());
        }
    }
    if let Ok(raw) = fs::read_to_string(client_id_file()) {
        let id = raw.trim();
        if valid_client_id(id) {
            return Some(id.to_string());
        }
    }
    Some(DEFAULT_CLIENT_ID.to_string())
}

pub fn configured_asset() -> Option<String> {
    if let Ok(asset) = std::env::var("WESTFY_DISCORD_ASSET")
        .or_else(|_| std::env::var("RUSTIFY_DISCORD_ASSET"))
    {
        let trimmed = asset.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let path = data_dir().join("discord_asset.txt");
    let raw = fs::read_to_string(path).ok()?;
    let asset = raw.trim();
    (!asset.is_empty()).then(|| asset.to_string())
}

pub fn valid_client_id(id: &str) -> bool {
    let id = id.trim();
    (17..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

/// Starts desktop Rich Presence using the configured (or default WESTFY) Discord application.
pub fn spawn() -> Option<DiscordPresence> {
    let id = configured_client_id().unwrap_or_else(|| DEFAULT_CLIENT_ID.to_string());
    Some(spawn_with_client_id(&id, configured_asset()))
}

/// Performs only the IPC handshake (for diagnostics / CLI tests).
pub fn test_handshake(client_id: &str) -> bool {
    imp::connect_and_handshake(client_id.trim()).is_some()
}

/// Starts Rich Presence with an explicit client id (used by tests/CLI).
pub fn spawn_with_client_id(client_id: &str, asset: Option<String>) -> DiscordPresence {
    let (tx, rx) = mpsc::channel::<Option<DiscordActivity>>();
    let client_id = client_id.trim().to_string();
    let connected = Arc::new(AtomicBool::new(false));
    let status = connected.clone();
    thread::spawn(move || run_loop(client_id, asset, rx, status));
    DiscordPresence { tx, connected }
}

fn truncate_field(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            break;
        }
        out.push(ch);
    }
    out
}

fn activity_json(activity: &DiscordActivity, asset: Option<&str>) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert(
        "details".into(),
        json!(truncate_field(&activity.details, 128)),
    );
    obj.insert("type".into(), json!(2)); // Listening
    if !activity.state.is_empty() {
        obj.insert("state".into(), json!(truncate_field(&activity.state, 128)));
    }
    if let Some(start) = activity.start_timestamp {
        let mut times = json!({ "start": start });
        if let Some(end) = activity.end_timestamp.filter(|&end| end > start) {
            times["end"] = json!(end);
        }
        obj.insert("timestamps".into(), times);
    }
    let logo = asset.filter(|s| !s.is_empty()).unwrap_or(WESTFY_LOGO_URL);
    let mut assets = if let Some(cover) = &activity.cover {
        json!({ "large_image": cover })
    } else {
        json!({ "large_image": logo })
    };
    if let Some(album) = activity
        .album
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        assets["large_text"] = json!(truncate_field(album, 128));
    }
    assets["small_image"] = json!(logo);
    assets["small_text"] = json!("WESTFY");
    if let Some(url) = &activity.link {
        obj.insert("details_url".into(), json!(url));
        if activity.cover.is_some() {
            assets["large_url"] = json!(url);
        }
    }
    obj.insert("assets".into(), assets);
    if let Some(label) = activity
        .button_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        obj.insert(
            "buttons".into(),
            json!([{ "label": truncate_field(label, 32), "url": RELEASE_URL }]),
        );
    }
    Value::Object(obj)
}

fn set_activity_json(
    pid: u32,
    activity: Option<&DiscordActivity>,
    asset: Option<&str>,
    nonce: u64,
) -> Value {
    let act = match activity {
        Some(a) => activity_json(a, asset),
        None => Value::Null,
    };
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid, "activity": act },
        "nonce": format!("westfy-{nonce}")
    })
}

fn run_loop(
    client_id: String,
    asset: Option<String>,
    rx: Receiver<Option<DiscordActivity>>,
    status: Arc<AtomicBool>,
) {
    let mut conn: Option<imp::Pipe> = None;
    let mut pending: Option<Option<DiscordActivity>> = None;
    let mut nonce = 1u64;
    let mut last = None;
    loop {
        status.store(conn.is_some(), Ordering::Relaxed);
        if conn.is_none() {
            // A disconnected Discord must not leave a retry thread alive after
            // sign-out or publish stale activity when Discord finally starts.
            loop {
                match rx.try_recv() {
                    Ok(activity) => pending = Some(activity),
                    Err(mpsc::TryRecvError::Disconnected) => return,
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            let msg = match pending.take() {
                Some(m) => Some(m),
                None => match rx.recv_timeout(Duration::from_secs(2)) {
                    Ok(m) => Some(m),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                },
            };
            if let Some(m) = msg {
                last = m.clone();
                if m.is_none() {
                    continue;
                }
                match imp::connect_and_handshake(&client_id) {
                    Some(pipe) => {
                        conn = Some(pipe);
                        if send_activity(
                            conn.as_mut().unwrap(),
                            pid(),
                            m.as_ref(),
                            asset.as_deref(),
                            &mut nonce,
                        )
                        .is_err()
                        {
                            conn = None;
                            pending = Some(m);
                            thread::sleep(Duration::from_secs(5));
                        }
                    }
                    None => {
                        pending = Some(m);
                        thread::sleep(Duration::from_millis(1000));
                    }
                }
            }
            continue;
        }
        if let Some(m) = pending.take() {
            if send_activity(
                conn.as_mut().unwrap(),
                pid(),
                m.as_ref(),
                asset.as_deref(),
                &mut nonce,
            )
            .is_err()
            {
                conn = None;
                pending = Some(m);
            }
            continue;
        }
        let pipe = conn.as_mut().unwrap();
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(mut m) => {
                while let Ok(latest) = rx.try_recv() {
                    m = latest;
                }
                last = m.clone();
                if send_activity(pipe, pid(), m.as_ref(), asset.as_deref(), &mut nonce).is_err() {
                    conn = None;
                    pending = Some(m);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if !pipe.is_connected() {
                    conn = None;
                    pending = Some(last.clone());
                } else {
                    pipe.drain_available();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = send_activity(pipe, pid(), None, asset.as_deref(), &mut nonce);
                return;
            }
        }
    }
}

fn pid() -> u32 {
    std::process::id()
}

fn send_activity(
    pipe: &mut imp::Pipe,
    pid: u32,
    activity: Option<&DiscordActivity>,
    asset: Option<&str>,
    nonce: &mut u64,
) -> Result<Value, ()> {
    let msg = set_activity_json(pid, activity, asset, *nonce);
    *nonce = nonce.wrapping_add(1);
    let data = serde_json::to_vec(&msg).map_err(|_| ())?;
    pipe.write_frame(1, &data).map_err(|_| ())?;
    // A successful pipe write does not mean Discord accepted the activity.
    for _ in 0..5 {
        let (op, bytes) = pipe.read_frame(Duration::from_secs(2)).ok_or(())?;
        match op {
            3 => pipe.write_frame(4, &bytes)?,
            1 => {
                let v: Value = serde_json::from_slice(&bytes).map_err(|_| ())?;
                if let Some(ok) = accepted(&v, &msg) {
                    return if ok { Ok(v) } else { Err(()) };
                }
            }
            _ => return Err(()),
        }
    }
    Err(())
}

fn ready(payload: &[u8]) -> bool {
    serde_json::from_slice::<Value>(payload).is_ok_and(|v| v["evt"] == "READY")
}

fn accepted(reply: &Value, request: &Value) -> Option<bool> {
    if reply["nonce"] != request["nonce"] {
        return None;
    }
    Some(reply["cmd"] == "SET_ACTIVITY" && reply["evt"] != "ERROR")
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::ptr;
    use std::time::Duration;

    type Handle = *mut c_void;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            sa: *mut c_void,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn WriteFile(
            handle: Handle,
            buf: *const u8,
            len: u32,
            written: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
        fn ReadFile(
            handle: Handle,
            buf: *mut u8,
            len: u32,
            read: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
        fn PeekNamedPipe(
            handle: Handle,
            buf: *mut c_void,
            len: u32,
            read: *mut u32,
            avail: *mut u32,
            left: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    pub struct Pipe {
        handle: Handle,
    }

    unsafe impl Send for Pipe {}

    impl Drop for Pipe {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }

    impl Pipe {
        pub fn write_frame(&mut self, op: u32, payload: &[u8]) -> Result<(), ()> {
            let mut header = [0u8; 8];
            header[0..4].copy_from_slice(&op.to_le_bytes());
            header[4..8].copy_from_slice(&(payload.len() as u32).to_le_bytes());
            self.write_all(&header)?;
            self.write_all(payload)
        }

        fn write_all(&mut self, mut data: &[u8]) -> Result<(), ()> {
            while !data.is_empty() {
                let mut written = 0u32;
                let ok = unsafe {
                    WriteFile(
                        self.handle,
                        data.as_ptr(),
                        data.len() as u32,
                        &mut written,
                        ptr::null_mut(),
                    )
                };
                if ok == 0 || written == 0 {
                    return Err(());
                }
                data = &data[written as usize..];
            }
            Ok(())
        }

        /// Reads a complete frame if one is available, otherwise `None`.
        pub fn read_frame(&mut self, timeout: Duration) -> Option<(u32, Vec<u8>)> {
            let mut header = [0u8; 8];
            if !self.read_exact_timeout(&mut header, timeout) {
                return None;
            }
            let op = u32::from_le_bytes(header[0..4].try_into().ok()?);
            let len = u32::from_le_bytes(header[4..8].try_into().ok()?) as usize;
            if len > 1024 * 1024 {
                return None;
            }
            let mut payload = vec![0u8; len];
            if len > 0 && !self.read_exact_timeout(&mut payload, timeout) {
                return None;
            }
            Some((op, payload))
        }

        fn read_exact_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> bool {
            let start = std::time::Instant::now();
            let mut got = 0usize;
            while got < buf.len() {
                let mut avail = 0u32;
                let peeked = unsafe {
                    PeekNamedPipe(
                        self.handle,
                        ptr::null_mut(),
                        0,
                        ptr::null_mut(),
                        &mut avail,
                        ptr::null_mut(),
                    )
                };
                if peeked == 0 {
                    return false;
                }
                if avail > 0 {
                    let mut read = 0u32;
                    let want = ((buf.len() - got) as u32).min(avail);
                    let ok = unsafe {
                        ReadFile(
                            self.handle,
                            buf[got..].as_mut_ptr(),
                            want,
                            &mut read,
                            ptr::null_mut(),
                        )
                    };
                    if ok == 0 || read == 0 {
                        return false;
                    }
                    got += read as usize;
                    continue;
                }
                if start.elapsed() > timeout {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            true
        }

        pub fn is_connected(&mut self) -> bool {
            let mut avail = 0u32;
            let ok = unsafe {
                PeekNamedPipe(
                    self.handle,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    &mut avail,
                    ptr::null_mut(),
                )
            };
            ok != 0
        }

        pub fn drain_available(&mut self) {
            while self.is_connected() {
                let mut avail = 0u32;
                let ok = unsafe {
                    PeekNamedPipe(
                        self.handle,
                        ptr::null_mut(),
                        0,
                        ptr::null_mut(),
                        &mut avail,
                        ptr::null_mut(),
                    )
                };
                if ok == 0 || avail == 0 {
                    return;
                }
                let mut buf = [0u8; 2048];
                let mut read = 0u32;
                let ok = unsafe {
                    ReadFile(
                        self.handle,
                        buf.as_mut_ptr(),
                        buf.len() as u32,
                        &mut read,
                        ptr::null_mut(),
                    )
                };
                if ok == 0 || read == 0 {
                    return;
                }
            }
        }
    }

    fn open_pipe(index: usize) -> Option<Pipe> {
        let path: Vec<u16> = format!("\\\\.\\pipe\\discord-ipc-{index}")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                ptr::null_mut(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            None
        } else {
            Some(Pipe { handle })
        }
    }

    pub fn connect_and_handshake(client_id: &str) -> Option<Pipe> {
        for index in 0..10 {
            let Some(mut pipe) = open_pipe(index) else {
                continue;
            };
            let handshake = serde_json::json!({ "v": 1, "client_id": client_id }).to_string();
            if pipe.write_frame(0, handshake.as_bytes()).is_err() {
                continue;
            }
            let Some((op, payload)) = pipe.read_frame(Duration::from_secs(2)) else {
                continue;
            };
            if op != 1 {
                continue;
            }
            if super::ready(&payload) {
                return Some(pipe);
            }
        }
        None
    }
}

#[cfg(unix)]
mod imp {
    use std::io::{ErrorKind, Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::time::Duration;

    pub struct Pipe {
        stream: UnixStream,
    }

    impl Pipe {
        pub fn write_frame(&mut self, op: u32, payload: &[u8]) -> Result<(), ()> {
            let mut header = [0u8; 8];
            header[0..4].copy_from_slice(&op.to_le_bytes());
            header[4..8].copy_from_slice(&(payload.len() as u32).to_le_bytes());
            let _ = self.stream.set_write_timeout(Some(Duration::from_secs(2)));
            self.stream.write_all(&header).map_err(|_| ())?;
            self.stream.write_all(payload).map_err(|_| ())
        }

        pub fn read_frame(&mut self, timeout: Duration) -> Option<(u32, Vec<u8>)> {
            let _ = self
                .stream
                .set_read_timeout(Some(timeout.max(Duration::from_millis(10))));
            let mut header = [0u8; 8];
            self.stream.read_exact(&mut header).ok()?;
            let op = u32::from_le_bytes(header[0..4].try_into().ok()?);
            let len = u32::from_le_bytes(header[4..8].try_into().ok()?) as usize;
            if len > 1024 * 1024 {
                return None;
            }
            let mut payload = vec![0u8; len];
            if len > 0 && self.stream.read_exact(&mut payload).is_err() {
                return None;
            }
            Some((op, payload))
        }

        pub fn is_connected(&mut self) -> bool {
            if self.stream.set_nonblocking(true).is_err() {
                return false;
            }
            let mut probe = [0u8; 1];
            let alive = match self.stream.read(&mut probe) {
                Ok(0) => false,
                Ok(_) => true,
                Err(e) if e.kind() == ErrorKind::WouldBlock => true,
                Err(_) => false,
            };
            let _ = self.stream.set_nonblocking(false);
            alive
        }

        pub fn drain_available(&mut self) {
            if self.stream.set_nonblocking(true).is_err() {
                return;
            }
            let mut buf = [0u8; 2048];
            loop {
                match self.stream.read(&mut buf) {
                    Ok(0) => break,
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
            let _ = self.stream.set_nonblocking(false);
        }
    }

    fn socket_paths(index: usize) -> Vec<PathBuf> {
        let name = format!("discord-ipc-{index}");
        let mut dirs: Vec<PathBuf> = Vec::new();
        for key in ["XDG_RUNTIME_DIR", "TMPDIR"] {
            if let Some(dir) = std::env::var_os(key).filter(|v| !v.is_empty()) {
                dirs.push(PathBuf::from(&dir));
                dirs.push(
                    PathBuf::from(&dir)
                        .join("app")
                        .join("com.discordapp.Discord"),
                );
                dirs.push(PathBuf::from(&dir).join("snap.discord"));
            }
        }
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            let support = PathBuf::from(home)
                .join("Library")
                .join("Application Support");
            for app in ["discord", "discordcanary", "discordptb"] {
                dirs.push(support.join(app));
            }
        }
        dirs.push(PathBuf::from("/tmp"));
        dirs.sort();
        dirs.dedup();
        dirs.into_iter().map(|d| d.join(&name)).collect()
    }

    pub fn connect_and_handshake(client_id: &str) -> Option<Pipe> {
        for index in 0..10 {
            for path in socket_paths(index) {
                let Ok(stream) = UnixStream::connect(&path) else {
                    continue;
                };
                let mut pipe = Pipe { stream };
                let handshake = serde_json::json!({ "v": 1, "client_id": client_id }).to_string();
                if pipe.write_frame(0, handshake.as_bytes()).is_err() {
                    continue;
                }
                let Some((op, payload)) = pipe.read_frame(Duration::from_secs(2)) else {
                    continue;
                };
                if op != 1 {
                    continue;
                }
                if super::ready(&payload) {
                    return Some(pipe);
                }
            }
        }
        None
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    use std::time::Duration;

    pub struct Pipe;

    impl Pipe {
        pub fn write_frame(&mut self, _op: u32, _payload: &[u8]) -> Result<(), ()> {
            Err(())
        }
        pub fn is_connected(&mut self) -> bool {
            false
        }
        pub fn read_frame(&mut self, _timeout: Duration) -> Option<(u32, Vec<u8>)> {
            None
        }
        pub fn drain_available(&mut self) {}
    }

    pub fn connect_and_handshake(_client_id: &str) -> Option<Pipe> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_client_id() {
        assert!(valid_client_id("302050872383242240"));
        assert!(valid_client_id("123456789012345678"));
        assert!(!valid_client_id("12345"));
        assert!(!valid_client_id("PASTE_DISCORD_APP_CLIENT_ID"));
        assert!(!valid_client_id("30205087238324224a"));
        assert!(!valid_client_id(""));
    }

    #[test]
    fn built_in_application_id_is_valid() {
        assert_eq!(DEFAULT_CLIENT_ID, "1586149807959834818");
        assert!(valid_client_id(DEFAULT_CLIENT_ID));
    }

    #[test]
    fn activity_payload_shape() {
        let act = DiscordActivity {
            details: "Song".into(),
            state: "Artist".into(),
            start_timestamp: Some(123),
            ..Default::default()
        };
        let v = activity_json(&act, Some("logo"));
        assert_eq!(v["type"], 2);
        assert_eq!(v["details"], "Song");
        assert_eq!(v["state"], "Artist");
        assert_eq!(v["timestamps"]["start"], 123);
        assert_eq!(v["assets"]["large_image"], "logo");
        let payload = set_activity_json(42, Some(&act), None, 7);
        assert_eq!(payload["cmd"], "SET_ACTIVITY");
        assert_eq!(payload["args"]["pid"], 42);
        assert_eq!(payload["nonce"], "westfy-7");
        assert_eq!(
            accepted(&json!({"cmd":"SET_ACTIVITY","nonce":"westfy-7"}), &payload),
            Some(true)
        );
        assert_eq!(
            accepted(
                &json!({"cmd":"SET_ACTIVITY","evt":"ERROR","nonce":"westfy-7"}),
                &payload
            ),
            Some(false)
        );
        assert_eq!(accepted(&json!({"nonce":"other"}), &payload), None);
        let clear = set_activity_json(42, None, None, 8);
        assert!(clear["args"]["activity"].is_null());
    }

    #[test]
    fn listening_activity() {
        let track = Track {
            uri: "spotify:track:0123456789abcdefghijkL".into(),
            title: "Test track".into(),
            artist_names: "Artist".into(),
            art: crate::catalog::ImageSet {
                sources: vec![crate::catalog::ImageSource {
                    url: "https://i.scdn.co/image/abc123".into(),
                    ..Default::default()
                }],
            },
            album: Some(crate::catalog::AlbumRef {
                uri: "spotify:album:0123456789abcdefghijkL".into(),
                name: "Test album".into(),
            }),
            ..Default::default()
        };
        let activity =
            DiscordActivity::for_track(&track, 25_000, 180_000).with_download_button(true, "WESTFY İndir");
        let json = activity_json(&activity, None);
        assert_eq!(
            json["assets"]["large_image"],
            "https://i.scdn.co/image/abc123"
        );
        assert_eq!(json["assets"]["large_text"], "Test album");
        assert_eq!(json["assets"]["small_image"], WESTFY_LOGO_URL);
        assert_eq!(json["assets"]["small_text"], "WESTFY");
        assert_eq!(json["buttons"][0]["label"], "WESTFY İndir");
        assert_eq!(json["buttons"][0]["url"], RELEASE_URL);
        assert_eq!(
            json["details_url"],
            "https://open.spotify.com/track/0123456789abcdefghijkL"
        );
        assert_eq!(json["assets"]["large_url"], json["details_url"]);
        assert_eq!(
            activity.end_timestamp.unwrap() - activity.start_timestamp.unwrap(),
            180
        );
        let long_tail = DiscordActivity::for_track(&track, 25_000, 180_900);
        assert_eq!(long_tail.end_timestamp.unwrap() - long_tail.start_timestamp.unwrap(), 180);
        assert_eq!(json["state"], "Artist");
        let local = Track {
            uri: "spotify:local:private".into(),
            ..track
        };
        let local = activity_json(
            &DiscordActivity::for_track(&local, 0, 0).with_download_button(false, ""),
            None,
        );
        assert!(local.get("buttons").is_none());
        assert!(local.get("details_url").is_none());
        assert!(local["assets"].get("large_url").is_none());
        assert_eq!(local["assets"]["large_image"], WESTFY_LOGO_URL);
        assert_eq!(local["assets"]["small_image"], WESTFY_LOGO_URL);
        assert!(public_link("spotify:episode:0123456789abcdefghijkL").is_some());
        assert!(public_link("spotify:track:0123456789abcdefghijkL?token").is_none());
        assert!(ready(br#"{"evt":"READY"}"#));
        assert!(!ready(br#"{"evt":"ERROR","data":"READY"}"#));
    }

    #[test]
    #[ignore = "briefly sets and clears a diagnostic activity in Discord desktop"]
    fn live_discord_application() {
        let mut pipe = imp::connect_and_handshake(DEFAULT_CLIENT_ID).expect("Discord READY");
        let mut nonce = 1;
        let mut activity = DiscordActivity::now("WESTFY", "Rich Presence")
            .with_download_button(true, "WESTFY İndir");
        activity.end_timestamp = activity.start_timestamp.map(|s| s + 60);
        activity.link = Some("https://open.spotify.com/".into());
        let reply = send_activity(&mut pipe, pid(), Some(&activity), None, &mut nonce);
        let cleared = send_activity(&mut pipe, pid(), None, None, &mut nonce);
        let data = &reply.expect("SET_ACTIVITY rejected")["data"];
        assert!(cleared.is_ok(), "clear rejected");
        assert_eq!(data["application_id"], DEFAULT_CLIENT_ID);
        assert_eq!(data["type"], 2);
        assert!(data["assets"]["large_image"].is_string());
        let start = data["timestamps"]["start"].as_u64().unwrap();
        let end = data["timestamps"]["end"].as_u64().unwrap();
        assert!(matches!(end - start, 60 | 60_000));
        assert_eq!(data["buttons"][0], "WESTFY İndir");
    }

    #[test]
    fn long_fields_are_truncated() {
        let s = "я".repeat(200);
        let out = truncate_field(&s, 128);
        assert_eq!(out.chars().count(), 128);
    }
}
