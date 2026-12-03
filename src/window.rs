use crate::engine::Shared;
use std::error::Error;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;

struct Atoms {
    active: u32,
    pid: u32,
    name: u32,
    utf8: u32,
}

pub fn run(shared: Arc<Shared>) {
    loop {
        match x11rb::connect(None) {
            Ok((connection, screen)) => {
                let root = connection.setup().roots[screen].root;
                shared.status.display.store(true, Ordering::Relaxed);
                let _ = watch(&connection, root, &shared);
            }
            Err(_) => {
                shared.status.display.store(false, Ordering::Relaxed);
            }
        }
        shared.status.display.store(false, Ordering::Relaxed);
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn atom(connection: &RustConnection, name: &[u8]) -> Result<u32, Box<dyn Error>> {
    Ok(connection.intern_atom(false, name)?.reply()?.atom)
}

fn watch(connection: &RustConnection, root: Window, shared: &Shared) -> Result<(), Box<dyn Error>> {
    connection.xfixes_query_version(5, 0)?.reply()?;
    let atoms = Atoms {
        active: atom(connection, b"_NET_ACTIVE_WINDOW")?,
        pid: atom(connection, b"_NET_WM_PID")?,
        name: atom(connection, b"_NET_WM_NAME")?,
        utf8: atom(connection, b"UTF8_STRING")?,
    };
    let mut last_window = 0;
    let mut last_game: Option<&'static str> = None;
    loop {
        let active = connection
            .get_property(false, root, atoms.active, AtomEnum::WINDOW, 0, 1)?
            .reply()?
            .value32()
            .and_then(|mut v| v.next())
            .unwrap_or(0);
        if active != last_window {
            last_window = active;
            last_game = if active == 0 { None } else { identify(connection, active, &atoms).unwrap_or(None) };
            if let Ok(mut game) = shared.status.game.lock() {
                *game = last_game.unwrap_or("").to_string();
            }
        }
        let focused = last_game.is_some();
        let hidden = if focused { cursor_hidden(connection)? } else { false };
        shared.status.focused.store(focused, Ordering::Relaxed);
        shared.status.in_game.store(focused && hidden, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn cursor_hidden(connection: &RustConnection) -> Result<bool, Box<dyn Error>> {
    let image = connection.xfixes_get_cursor_image()?.reply()?;
    if image.width == 0 || image.height == 0 {
        return Ok(true);
    }
    Ok(image.cursor_image.iter().all(|pixel| pixel >> 24 == 0))
}

fn text_property(connection: &RustConnection, window: Window, property: u32, kind: u32) -> String {
    connection
        .get_property(false, window, property, kind, 0, 256)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| String::from_utf8_lossy(&reply.value).into_owned())
        .unwrap_or_default()
}

fn identify(connection: &RustConnection, window: Window, atoms: &Atoms) -> Result<Option<&'static str>, Box<dyn Error>> {
    let pid = connection
        .get_property(false, window, atoms.pid, AtomEnum::CARDINAL, 0, 1)?
        .reply()?
        .value32()
        .and_then(|mut v| v.next());
    let mut title = text_property(connection, window, atoms.name, atoms.utf8);
    if title.is_empty() {
        title = text_property(connection, window, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into());
    }
    let class = text_property(connection, window, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into());
    Ok(identify_process(pid, &title, &class))
}

pub fn identify_process(pid: Option<u32>, title: &str, class: &str) -> Option<&'static str> {
    let (command, exe) = match pid {
        Some(pid) if pid > 0 => (
            std::fs::read(format!("/proc/{pid}/cmdline")).map(|b| String::from_utf8_lossy(&b).replace('\0', " ")).unwrap_or_default(),
            std::fs::read_link(format!("/proc/{pid}/exe")).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        ),
        _ => (String::new(), String::new()),
    };
    classify(&command, &exe, title, class)
}

pub fn classify(command: &str, exe: &str, title: &str, class: &str) -> Option<&'static str> {
    let command = command.to_lowercase();
    let exe = exe.to_lowercase();
    let title = title.to_lowercase();
    let class = class.to_lowercase();
    let known_process = !exe.is_empty();
    if known_process && !exe.contains("java") && !exe.contains("lunar") {
        return None;
    }
    let all = format!("{command} {exe}");
    if all.contains("lunarclient") || all.contains(".lunarclient") || title.starts_with("lunar client") {
        return Some("Lunar Client");
    }
    if all.contains("oneclient") || all.contains("polyfrost") {
        return Some("OneClient");
    }
    if all.contains("prismlauncher") {
        return Some("Prism Launcher");
    }
    if all.contains("badlion") || title.starts_with("badlion") {
        return Some("Badlion");
    }
    if all.contains("feather") {
        return Some("Feather");
    }
    if all.contains("knotclient") || all.contains("net.fabricmc") {
        return Some("Fabric");
    }
    if all.contains("net.minecraft") || all.contains("minecraft") {
        return Some("Minecraft");
    }
    if !known_process && (title.starts_with("minecraft") || class.contains("minecraft") || class.contains("lwjgl")) {
        return Some("Minecraft");
    }
    None
}
