use crate::engine::Shared;
use crate::window::identify_process;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

const SERVICE: &str = "dev.myself.Clicker";
const SCRIPT_NAME: &str = "myselfclicker";
const SCRIPT: &str = r#"var lastMove = 0;
function report(w) {
    if (!w) {
        callDBus("dev.myself.Clicker", "/Clicker", "dev.myself.Clicker", "Active", "0", "", "");
        return;
    }
    callDBus("dev.myself.Clicker", "/Clicker", "dev.myself.Clicker", "Active", String(w.pid), String(w.caption), String(w.resourceClass));
}
workspace.windowActivated.connect(report);
report(workspace.activeWindow);
workspace.cursorPosChanged.connect(function () {
    var now = Date.now();
    if (now - lastMove > 30) {
        lastMove = now;
        callDBus("dev.myself.Clicker", "/Clicker", "dev.myself.Clicker", "Moved");
    }
});
"#;

struct Bridge {
    shared: Arc<Shared>,
}

#[zbus::interface(name = "dev.myself.Clicker")]
impl Bridge {
    fn active(&self, pid: String, caption: String, class: String) {
        let pid = pid.trim().parse::<u32>().ok().filter(|p| *p > 0);
        let game = identify_process(pid, &caption, &class);
        let status = &self.shared.status;
        if let Ok(mut name) = status.kwin_game.lock() {
            *name = game.unwrap_or("").to_string();
        }
        status.kwin_focused.store(game.is_some(), Ordering::Relaxed);
    }

    fn moved(&self) {
        self.shared.cursor_moved();
    }
}

fn script_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("myselfclicker-kwin.js")
}

fn load(connection: &zbus::blocking::Connection) -> zbus::Result<()> {
    let path = script_path();
    std::fs::write(&path, SCRIPT).map_err(|e| zbus::Error::Failure(e.to_string()))?;
    let scripting = zbus::blocking::Proxy::new(connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting")?;
    let _: bool = scripting.call("unloadScript", &(SCRIPT_NAME,)).unwrap_or(false);
    let id: i32 = scripting.call("loadScript", &(path.to_string_lossy().to_string(), SCRIPT_NAME))?;
    if id < 0 {
        return Err(zbus::Error::Failure("script not loaded".into()));
    }
    let script = zbus::blocking::Proxy::new(connection, "org.kde.KWin", format!("/Scripting/Script{id}"), "org.kde.kwin.Script")?;
    script.call::<_, _, ()>("run", &())?;
    Ok(())
}

fn loaded(connection: &zbus::blocking::Connection) -> bool {
    zbus::blocking::Proxy::new(connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting")
        .and_then(|p| p.call::<_, _, bool>("isScriptLoaded", &(SCRIPT_NAME,)))
        .unwrap_or(false)
}

pub fn unload() {
    if let Ok(connection) = zbus::blocking::Connection::session() {
        if let Ok(scripting) = zbus::blocking::Proxy::new(&connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting") {
            let _: zbus::Result<bool> = scripting.call("unloadScript", &(SCRIPT_NAME,));
        }
    }
    let _ = std::fs::remove_file(script_path());
}

fn serve(shared: &Arc<Shared>) -> zbus::Result<()> {
    let connection = zbus::blocking::connection::Builder::session()?
        .name(SERVICE)?
        .serve_at("/Clicker", Bridge { shared: shared.clone() })?
        .build()?;
    load(&connection)?;
    shared.status.kwin.store(true, Ordering::Relaxed);
    loop {
        std::thread::sleep(Duration::from_secs(5));
        if !loaded(&connection) {
            load(&connection)?;
        }
    }
}

pub fn run(shared: Arc<Shared>) {
    loop {
        let _ = serve(&shared);
        shared.status.kwin.store(false, Ordering::Relaxed);
        shared.status.kwin_focused.store(false, Ordering::Relaxed);
        std::thread::sleep(Duration::from_secs(5));
    }
}
