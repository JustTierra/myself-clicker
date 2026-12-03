use crate::config::{Config, Mode, Pattern as PatternKind};
use crate::input::{self, Device, InputEvent, VirtualMouse, BTN_LEFT, BTN_RIGHT, EV_KEY, EV_REL, EV_SYN, KEY_ESC, KEY_LEFTSHIFT, KEY_RIGHTSHIFT, REL_WHEEL, REL_X, REL_Y};
use crate::pattern::{Pattern, Settings};
use crate::random::Random;
use std::collections::{HashSet, VecDeque};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

pub fn millis() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1000
}

const LEFT: usize = 0;
const CODES: [u16; 2] = [BTN_LEFT, BTN_RIGHT];

#[derive(Default)]
pub struct Status {
    pub active: AtomicBool,
    pub display: AtomicBool,
    pub focused: AtomicBool,
    pub in_game: AtomicBool,
    pub game: Mutex<String>,
    pub kwin: AtomicBool,
    pub kwin_focused: AtomicBool,
    pub kwin_game: Mutex<String>,
    pub cursor_at: AtomicU64,
    pub motion_at: AtomicU64,
    pub evidence_game: AtomicBool,
    pub evidence_at: AtomicU64,
    pub motion_mark: AtomicU64,
    pub slot: AtomicUsize,
    pub clicks: AtomicU64,
    pub cps: [AtomicU32; 2],
    pub clicking: [AtomicBool; 2],
    pub mice: AtomicUsize,
    pub keyboards: AtomicUsize,
    pub denied: AtomicBool,
    pub uinput_error: Mutex<Option<String>>,
    pub capture: AtomicBool,
    pub captured: AtomicI32,
}

pub struct Shared {
    pub config: RwLock<Config>,
    pub status: Status,
    held: [AtomicBool; 2],
    managed: [AtomicBool; 2],
    shift: AtomicUsize,
    motion_x: AtomicI64,
    motion_y: AtomicI64,
    target: Mutex<[Option<Arc<VirtualMouse>>; 2]>,
    signal: (Mutex<()>, Condvar),
}

impl Shared {
    pub fn new(config: Config) -> Shared {
        let shared = Shared {
            config: RwLock::new(config),
            status: Status::default(),
            held: Default::default(),
            managed: Default::default(),
            shift: AtomicUsize::new(0),
            motion_x: AtomicI64::new(0),
            motion_y: AtomicI64::new(0),
            target: Mutex::new([None, None]),
            signal: (Mutex::new(()), Condvar::new()),
        };
        shared.status.active.store(true, Ordering::Relaxed);
        shared.status.captured.store(-1, Ordering::Relaxed);
        shared
    }

    fn config(&self) -> Config {
        self.config.read().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn detection(&self) -> bool {
        self.status.display.load(Ordering::Relaxed) || self.status.kwin.load(Ordering::Relaxed)
    }

    pub fn game_focused(&self) -> bool {
        self.status.focused.load(Ordering::Relaxed) || self.status.kwin_focused.load(Ordering::Relaxed)
    }

    pub fn game_name(&self) -> String {
        let source = if self.status.focused.load(Ordering::Relaxed) { &self.status.game } else { &self.status.kwin_game };
        source.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn cursor_moved(&self) {
        self.status.cursor_at.store(millis(), Ordering::Relaxed);
        self.status.motion_mark.store(0, Ordering::Relaxed);
    }

    fn remember(&self, in_game: bool, now: u64) -> Option<bool> {
        self.status.evidence_game.store(in_game, Ordering::Relaxed);
        self.status.evidence_at.store(now, Ordering::Relaxed);
        Some(in_game)
    }

    pub fn game_state(&self) -> Option<bool> {
        if self.status.focused.load(Ordering::Relaxed) {
            return Some(self.status.in_game.load(Ordering::Relaxed));
        }
        if !self.status.kwin_focused.load(Ordering::Relaxed) {
            return if self.detection() { Some(false) } else { None };
        }
        let now = millis();
        if now.saturating_sub(self.status.cursor_at.load(Ordering::Relaxed)) < 250 {
            return self.remember(false, now);
        }
        let mark = self.status.motion_mark.load(Ordering::Relaxed);
        if mark != 0 && now.saturating_sub(mark) >= 80 {
            return self.remember(true, now);
        }
        if now.saturating_sub(self.status.evidence_at.load(Ordering::Relaxed)) < 2000 {
            Some(self.status.evidence_game.load(Ordering::Relaxed))
        } else {
            None
        }
    }

    pub fn in_game_now(&self) -> bool {
        self.game_state().unwrap_or(true)
    }

    fn focused(&self) -> bool {
        !self.detection() || self.game_focused()
    }

    fn weapon(&self, config: &Config) -> bool {
        !config.weapon_only || (config.weapon_slots >> self.status.slot.load(Ordering::Relaxed)) & 1 == 1
    }

    fn select_slot(&self, slot: usize) {
        self.status.slot.store(slot % 9, Ordering::Relaxed);
    }

    fn scroll(&self, notches: i32) {
        let current = self.status.slot.load(Ordering::Relaxed) as i32;
        self.select_slot((current - notches).rem_euclid(9) as usize);
    }

    fn base(&self, config: &Config) -> bool {
        config.left_enabled && self.status.active.load(Ordering::Relaxed) && self.focused() && self.weapon(config)
    }

    fn inventory_ready(&self, config: &Config) -> bool {
        config.inventory && self.detection() && self.game_focused() && self.status.active.load(Ordering::Relaxed) && self.shift.load(Ordering::Relaxed) > 0
    }

    fn takes_over(&self) -> bool {
        let config = self.config();
        self.base(&config) || self.inventory_ready(&config)
    }

    fn begin(&self, side: usize, mouse: &Arc<VirtualMouse>) {
        if let Ok(mut target) = self.target.lock() {
            target[side] = Some(mouse.clone());
        }
        self.managed[side].store(true, Ordering::SeqCst);
        self.held[side].store(true, Ordering::SeqCst);
        let _guard = self.signal.0.lock();
        self.signal.1.notify_all();
    }

    fn end(&self, side: usize) {
        self.held[side].store(false, Ordering::SeqCst);
        let _guard = self.signal.0.lock();
        self.signal.1.notify_all();
    }

    fn key(&self, code: u16, value: i32) -> bool {
        if value == 1 && self.status.capture.load(Ordering::SeqCst) && code != BTN_LEFT && code != BTN_RIGHT {
            self.status.captured.store(if code == KEY_ESC { 0 } else { code as i32 }, Ordering::SeqCst);
            self.status.capture.store(false, Ordering::SeqCst);
            return true;
        }
        if value == 1 && (2..=10).contains(&code) && self.game_focused() && self.in_game_now() {
            self.select_slot((code - 2) as usize);
        }
        if code == KEY_LEFTSHIFT || code == KEY_RIGHTSHIFT {
            if value == 1 {
                self.shift.fetch_add(1, Ordering::Relaxed);
            } else if value == 0 {
                let mut current = self.shift.load(Ordering::Relaxed);
                while current > 0 {
                    match self.shift.compare_exchange_weak(current, current - 1, Ordering::Relaxed, Ordering::Relaxed) {
                        Ok(_) => break,
                        Err(actual) => current = actual,
                    }
                }
            }
        }
        let config = self.config();
        if config.bind != 0 && code == config.bind && value != 2 {
            match config.mode {
                Mode::Toggle if value == 1 => {
                    self.status.active.fetch_xor(true, Ordering::Relaxed);
                }
                Mode::Hold => self.status.active.store(value == 1, Ordering::Relaxed),
                _ => {}
            }
        }
        false
    }

    pub fn mode_changed(&self, mode: Mode) {
        match mode {
            Mode::Always => self.status.active.store(true, Ordering::Relaxed),
            Mode::Hold => self.status.active.store(false, Ordering::Relaxed),
            Mode::Toggle => {}
        }
    }
}

pub fn start(shared: Arc<Shared>) {
    let clicks = shared.clone();
    std::thread::Builder::new().name("clicker".into()).spawn(move || clicker(clicks, LEFT)).ok();
    std::thread::Builder::new().name("devices".into()).spawn(move || devices(shared)).ok();
}

fn devices(shared: Arc<Shared>) {
    let handled: Arc<Mutex<HashSet<PathBuf>>> = Arc::new(Mutex::new(HashSet::new()));
    loop {
        let mut denied = false;
        for path in input::event_paths() {
            if handled.lock().map(|h| h.contains(&path)).unwrap_or(true) {
                continue;
            }
            let device = match Device::open(&path) {
                Ok(device) => device,
                Err(error) => {
                    denied |= error.kind() == ErrorKind::PermissionDenied;
                    continue;
                }
            };
            if device.is_mouse() {
                match VirtualMouse::clone_of(&device) {
                    Ok(mouse) => {
                        if device.grab(true).is_ok() {
                            if let Ok(mut h) = handled.lock() {
                                h.insert(path.clone());
                            }
                            if let Ok(mut error) = shared.status.uinput_error.lock() {
                                *error = None;
                            }
                            shared.status.mice.fetch_add(1, Ordering::Relaxed);
                            let shared = shared.clone();
                            let handled = handled.clone();
                            std::thread::Builder::new()
                                .name("mouse".into())
                                .spawn(move || {
                                    proxy(&shared, device, Arc::new(mouse));
                                    shared.status.mice.fetch_sub(1, Ordering::Relaxed);
                                    if let Ok(mut h) = handled.lock() {
                                        h.remove(&path);
                                    }
                                })
                                .ok();
                        }
                    }
                    Err(error) => {
                        if let Ok(mut slot) = shared.status.uinput_error.lock() {
                            *slot = Some(error.to_string());
                        }
                    }
                }
            } else if device.is_keyboard() {
                if let Ok(mut h) = handled.lock() {
                    h.insert(path.clone());
                }
                shared.status.keyboards.fetch_add(1, Ordering::Relaxed);
                let shared = shared.clone();
                let handled = handled.clone();
                std::thread::Builder::new()
                    .name("keyboard".into())
                    .spawn(move || {
                        keyboard(&shared, device);
                        shared.status.keyboards.fetch_sub(1, Ordering::Relaxed);
                        if let Ok(mut h) = handled.lock() {
                            h.remove(&path);
                        }
                    })
                    .ok();
            }
        }
        shared.status.denied.store(denied && shared.status.mice.load(Ordering::Relaxed) == 0, Ordering::Relaxed);
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn keyboard(shared: &Shared, mut device: Device) {
    let mut events = [InputEvent::default(); 64];
    while let Ok(count) = device.read(&mut events) {
        if count == 0 {
            break;
        }
        for event in &events[..count] {
            if event.kind == EV_KEY {
                shared.key(event.code, event.value);
            }
        }
    }
}

fn proxy(shared: &Shared, mut device: Device, mouse: Arc<VirtualMouse>) {
    let mut events = [InputEvent::default(); 64];
    let mut output: Vec<InputEvent> = Vec::with_capacity(64);
    while let Ok(count) = device.read(&mut events) {
        if count == 0 {
            break;
        }
        for event in &events[..count] {
            match event.kind {
                EV_KEY => {
                    if shared.key(event.code, event.value) {
                        continue;
                    }
                    if let Some(side) = CODES.iter().position(|c| *c == event.code) {
                        if side == LEFT && event.value == 1 && shared.takes_over() {
                            shared.begin(side, &mouse);
                            continue;
                        }
                        if shared.managed[side].load(Ordering::SeqCst) && shared.target_is(side, &mouse) {
                            if event.value == 0 {
                                shared.end(side);
                            }
                            continue;
                        }
                    }
                    output.push(*event);
                }
                EV_REL => {
                    if event.code == REL_WHEEL && event.value != 0 && shared.game_focused() && shared.in_game_now() {
                        shared.scroll(event.value);
                    }
                    if event.code == REL_X || event.code == REL_Y {
                        let axis = if event.code == REL_X { &shared.motion_x } else { &shared.motion_y };
                        axis.fetch_add(event.value as i64, Ordering::Relaxed);
                        let now = millis();
                        shared.status.motion_at.store(now, Ordering::Relaxed);
                        let _ = shared.status.motion_mark.compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed);
                    }
                    output.push(*event);
                }
                EV_SYN => output.push(*event),
                _ => {}
            }
        }
        if output.iter().any(|e| e.kind != EV_SYN) {
            mouse.write(&output);
        }
        output.clear();
    }
    for side in 0..CODES.len() {
        if shared.target_is(side, &mouse) {
            shared.end(side);
        }
    }
    let _ = device.grab(false);
}

impl Shared {
    fn target_is(&self, side: usize, mouse: &Arc<VirtualMouse>) -> bool {
        self.target.lock().map(|t| t[side].as_ref().map(|m| Arc::ptr_eq(m, mouse)).unwrap_or(false)).unwrap_or(false)
    }
}

fn wait_until(deadline: Instant, keep: &dyn Fn() -> bool) -> bool {
    loop {
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        if !keep() {
            return false;
        }
        let remaining = deadline - now;
        if remaining > Duration::from_micros(1500) {
            std::thread::sleep((remaining - Duration::from_micros(1000)).min(Duration::from_millis(4)));
        } else {
            std::hint::spin_loop();
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Action {
    Hold,
    Click,
    Inventory,
}

fn clicker(shared: Arc<Shared>, side: usize) {
    let start = Instant::now();
    let mut random = Random::new();
    let mut pattern = Pattern::default();
    let mut recent: VecDeque<Instant> = VecDeque::new();
    let code = CODES[side];
    loop {
        {
            let guard = shared.signal.0.lock().unwrap_or_else(|e| e.into_inner());
            if !shared.held[side].load(Ordering::SeqCst) {
                let _ = shared.signal.1.wait_timeout(guard, Duration::from_millis(250));
            }
        }
        if !shared.held[side].load(Ordering::SeqCst) {
            shared.managed[side].store(false, Ordering::SeqCst);
            update_cps(&shared, side, &mut recent);
            continue;
        }
        let Some(mouse) = shared.target.lock().ok().and_then(|t| t[side].clone()) else {
            shared.held[side].store(false, Ordering::SeqCst);
            continue;
        };
        pattern.reset();
        shared.motion_x.store(0, Ordering::Relaxed);
        shared.motion_y.store(0, Ordering::Relaxed);
        let held = || shared.held[side].load(Ordering::SeqCst);
        let mut pressed = false;
        let mut previous = Action::Hold;
        let mut deadline = Instant::now();
        let mut last_press = Instant::now();
        while held() {
            let config = shared.config();
            let state = shared.game_state();
            let action = if shared.base(&config) && (state == Some(true) || (previous == Action::Click && state != Some(false))) {
                Action::Click
            } else if state == Some(false) && shared.inventory_ready(&config) {
                Action::Inventory
            } else {
                Action::Hold
            };
            if action != previous {
                if previous == Action::Hold && action != Action::Hold {
                    if pressed {
                        mouse.button(code, false);
                        pressed = false;
                        wait_until(Instant::now() + Duration::from_millis(8), &held);
                    }
                    deadline = Instant::now();
                    pattern.reset();
                }
                previous = action;
            }
            if action == Action::Hold {
                shared.status.clicking[side].store(false, Ordering::Relaxed);
                if !pressed {
                    mouse.button(code, true);
                    pressed = true;
                }
                wait_until(Instant::now() + Duration::from_millis(4), &held);
                continue;
            }
            shared.status.clicking[side].store(true, Ordering::Relaxed);
            let now = start.elapsed().as_secs_f64();
            let (down, up) = if action == Action::Inventory {
                let gap = pattern.inventory(config.inventory_randomize, &mut random, now);
                let press = random.interval(0.008, 0.016) as f64;
                (press, (gap - press).max(0.004))
            } else {
                let settings = Settings { cps: config.left_cps, butterfly: config.pattern == PatternKind::Butterfly, randomize: config.randomize, exhaust: config.exhaust };
                let dx = shared.motion_x.swap(0, Ordering::Relaxed) as f32;
                let dy = shared.motion_y.swap(0, Ordering::Relaxed) as f32;
                let elapsed = last_press.elapsed().as_secs_f32().max(0.01);
                let turn = (dx * dx + dy * dy).sqrt() * 0.05 * (0.05 / elapsed).min(1.0);
                let interval = pattern.press(&settings, turn, &mut random, now);
                (interval, interval)
            };
            last_press = Instant::now();
            mouse.button(code, true);
            shared.status.clicks.fetch_add(1, Ordering::Relaxed);
            recent.push_back(Instant::now());
            update_cps(&shared, side, &mut recent);
            deadline += Duration::from_secs_f64(down);
            if Instant::now() > deadline + Duration::from_millis(200) {
                deadline = Instant::now() + Duration::from_secs_f64(down);
            }
            wait_until(deadline, &|| true);
            mouse.button(code, false);
            pressed = false;
            deadline += Duration::from_secs_f64(up);
            if Instant::now() > deadline + Duration::from_millis(200) {
                deadline = Instant::now() + Duration::from_secs_f64(up);
            }
            if !wait_until(deadline, &held) {
                break;
            }
        }
        if pressed {
            mouse.button(code, false);
        }
        shared.status.clicking[side].store(false, Ordering::Relaxed);
        shared.managed[side].store(false, Ordering::SeqCst);
    }
}

fn update_cps(shared: &Shared, side: usize, recent: &mut VecDeque<Instant>) {
    let now = Instant::now();
    while recent.front().map(|t| now.duration_since(*t) > Duration::from_secs(1)).unwrap_or(false) {
        recent.pop_front();
    }
    shared.status.cps[side].store(recent.len() as u32, Ordering::Relaxed);
}
