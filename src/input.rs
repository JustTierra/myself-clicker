use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_REL: u16 = 0x02;
pub const SYN_REPORT: u16 = 0;
pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;
pub const REL_X: u16 = 0x00;
pub const REL_Y: u16 = 0x01;
pub const REL_WHEEL: u16 = 0x08;
pub const KEY_ESC: u16 = 1;
pub const KEY_LEFTSHIFT: u16 = 42;
pub const KEY_RIGHTSHIFT: u16 = 54;
const KEY_A: u16 = 30;
const KEY_SPACE: u16 = 57;
const KEY_MAX: u16 = 0x2ff;
const REL_MAX: u16 = 0x0f;
const PROP_MAX: u16 = 0x1f;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct InputEvent {
    sec: i64,
    usec: i64,
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

impl InputEvent {
    pub fn new(kind: u16, code: u16, value: i32) -> InputEvent {
        InputEvent { sec: 0, usec: 0, kind, code, value }
    }
}

#[repr(C)]
struct UinputSetup {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
    name: [u8; 80],
    ff_effects_max: u32,
}

const fn ioc(dir: u64, kind: u64, nr: u64, size: u64) -> u64 {
    (dir << 30) | (size << 16) | (kind << 8) | nr
}

const READ: u64 = 2;
const WRITE: u64 = 1;
const EVIOCGID: u64 = ioc(READ, b'E' as u64, 0x02, 8);
const EVIOCGRAB: u64 = ioc(WRITE, b'E' as u64, 0x90, 4);
const UI_DEV_CREATE: u64 = ioc(0, b'U' as u64, 1, 0);
const UI_DEV_DESTROY: u64 = ioc(0, b'U' as u64, 2, 0);
const UI_DEV_SETUP: u64 = ioc(WRITE, b'U' as u64, 3, std::mem::size_of::<UinputSetup>() as u64);
const UI_SET_EVBIT: u64 = ioc(WRITE, b'U' as u64, 100, 4);
const UI_SET_KEYBIT: u64 = ioc(WRITE, b'U' as u64, 101, 4);
const UI_SET_RELBIT: u64 = ioc(WRITE, b'U' as u64, 102, 4);
const UI_SET_PROPBIT: u64 = ioc(WRITE, b'U' as u64, 110, 4);

fn eviocgname(len: u64) -> u64 {
    ioc(READ, b'E' as u64, 0x06, len)
}

fn eviocgphys(len: u64) -> u64 {
    ioc(READ, b'E' as u64, 0x07, len)
}

fn eviocgprop(len: u64) -> u64 {
    ioc(READ, b'E' as u64, 0x09, len)
}

fn eviocgbit(ev: u16, len: u64) -> u64 {
    ioc(READ, b'E' as u64, 0x20 + ev as u64, len)
}

fn check(result: libc::c_int) -> io::Result<libc::c_int> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

fn ioctl_ptr<T>(file: &File, request: u64, value: *mut T) -> io::Result<libc::c_int> {
    check(unsafe { libc::ioctl(file.as_raw_fd(), request as _, value) })
}

fn ioctl_int(file: &File, request: u64, value: libc::c_int) -> io::Result<libc::c_int> {
    check(unsafe { libc::ioctl(file.as_raw_fd(), request as _, value) })
}

fn read_string(file: &File, request: fn(u64) -> u64) -> String {
    let mut buffer = [0u8; 256];
    match ioctl_ptr(file, request(buffer.len() as u64), buffer.as_mut_ptr()) {
        Ok(_) => {
            let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
            String::from_utf8_lossy(&buffer[..end]).into_owned()
        }
        Err(_) => String::new(),
    }
}

fn read_bits(file: &File, request: u64, max: u16) -> Vec<u8> {
    let mut bits = vec![0u8; max as usize / 8 + 1];
    if ioctl_ptr(file, request, bits.as_mut_ptr()).is_err() {
        bits.iter_mut().for_each(|b| *b = 0);
    }
    bits
}

pub fn has(bits: &[u8], code: u16) -> bool {
    bits.get(code as usize / 8).map(|b| b & (1 << (code % 8)) != 0).unwrap_or(false)
}

pub struct Device {
    file: File,
    pub name: String,
    phys: String,
    id: [u16; 4],
    keys: Vec<u8>,
    rels: Vec<u8>,
    props: Vec<u8>,
}

impl Device {
    pub fn open(path: &Path) -> io::Result<Device> {
        let file = OpenOptions::new().read(true).custom_flags(libc::O_CLOEXEC).open(path)?;
        let mut id = [0u16; 4];
        let _ = ioctl_ptr(&file, EVIOCGID, id.as_mut_ptr());
        let name = read_string(&file, eviocgname);
        let phys = read_string(&file, eviocgphys);
        let keys = read_bits(&file, eviocgbit(EV_KEY, (KEY_MAX / 8 + 1) as u64), KEY_MAX);
        let rels = read_bits(&file, eviocgbit(EV_REL, (REL_MAX / 8 + 1) as u64), REL_MAX);
        let props = read_bits(&file, eviocgprop((PROP_MAX / 8 + 1) as u64), PROP_MAX);
        Ok(Device { file, name, phys, id, keys, rels, props })
    }

    fn physical(&self) -> bool {
        !self.phys.is_empty()
    }

    pub fn is_mouse(&self) -> bool {
        self.physical() && has(&self.rels, REL_X) && has(&self.rels, REL_Y) && has(&self.keys, BTN_LEFT)
    }

    pub fn is_keyboard(&self) -> bool {
        self.physical() && has(&self.keys, KEY_A) && has(&self.keys, KEY_SPACE)
    }

    pub fn grab(&self, on: bool) -> io::Result<()> {
        ioctl_int(&self.file, EVIOCGRAB, if on { 1 } else { 0 }).map(|_| ())
    }

    pub fn read(&mut self, events: &mut [InputEvent]) -> io::Result<usize> {
        let size = std::mem::size_of::<InputEvent>();
        let bytes = unsafe { std::slice::from_raw_parts_mut(events.as_mut_ptr() as *mut u8, events.len() * size) };
        let read = self.file.read(bytes)?;
        Ok(read / size)
    }
}

pub struct VirtualMouse {
    file: Mutex<File>,
}

impl VirtualMouse {
    pub fn clone_of(device: &Device) -> io::Result<VirtualMouse> {
        let file = OpenOptions::new().write(true).custom_flags(libc::O_CLOEXEC | libc::O_NONBLOCK).open("/dev/uinput")?;
        ioctl_int(&file, UI_SET_EVBIT, EV_SYN as libc::c_int)?;
        ioctl_int(&file, UI_SET_EVBIT, EV_KEY as libc::c_int)?;
        ioctl_int(&file, UI_SET_EVBIT, EV_REL as libc::c_int)?;
        for code in 0..=KEY_MAX {
            if has(&device.keys, code) {
                ioctl_int(&file, UI_SET_KEYBIT, code as libc::c_int)?;
            }
        }
        for code in [BTN_LEFT, BTN_RIGHT] {
            ioctl_int(&file, UI_SET_KEYBIT, code as libc::c_int)?;
        }
        for code in 0..=REL_MAX {
            if has(&device.rels, code) {
                ioctl_int(&file, UI_SET_RELBIT, code as libc::c_int)?;
            }
        }
        for code in 0..=PROP_MAX {
            if has(&device.props, code) {
                ioctl_int(&file, UI_SET_PROPBIT, code as libc::c_int)?;
            }
        }
        let mut setup = UinputSetup {
            bustype: device.id[0],
            vendor: device.id[1],
            product: device.id[2],
            version: device.id[3],
            name: [0; 80],
            ff_effects_max: 0,
        };
        let name = device.name.as_bytes();
        let length = name.len().min(79);
        setup.name[..length].copy_from_slice(&name[..length]);
        ioctl_ptr(&file, UI_DEV_SETUP, &mut setup as *mut UinputSetup)?;
        ioctl_int(&file, UI_DEV_CREATE, 0)?;
        Ok(VirtualMouse { file: Mutex::new(file) })
    }

    pub fn write(&self, events: &[InputEvent]) {
        if events.is_empty() {
            return;
        }
        let size = std::mem::size_of::<InputEvent>();
        let bytes = unsafe { std::slice::from_raw_parts(events.as_ptr() as *const u8, events.len() * size) };
        if let Ok(mut file) = self.file.lock() {
            let _ = file.write_all(bytes);
        }
    }

    pub fn button(&self, code: u16, down: bool) {
        self.write(&[InputEvent::new(EV_KEY, code, down as i32), InputEvent::new(EV_SYN, SYN_REPORT, 0)]);
    }
}

impl Drop for VirtualMouse {
    fn drop(&mut self) {
        if let Ok(file) = self.file.lock() {
            let _ = ioctl_int(&file, UI_DEV_DESTROY, 0);
        }
    }
}

pub fn event_paths() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir("/dev/input")
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("event")).unwrap_or(false))
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    paths
}

pub fn key_name(code: u16) -> String {
    let named = match code {
        0 => "None",
        1 => "Esc",
        14 => "Backspace",
        15 => "Tab",
        28 => "Enter",
        29 => "LCtrl",
        42 => "LShift",
        54 => "RShift",
        56 => "LAlt",
        57 => "Space",
        58 => "CapsLock",
        97 => "RCtrl",
        100 => "RAlt",
        102 => "Home",
        103 => "Up",
        104 => "PageUp",
        105 => "Left",
        106 => "Right",
        107 => "End",
        108 => "Down",
        109 => "PageDown",
        110 => "Insert",
        111 => "Delete",
        12 => "-",
        13 => "=",
        26 => "[",
        27 => "]",
        39 => ";",
        40 => "'",
        41 => "`",
        43 => "\\",
        51 => ",",
        52 => ".",
        53 => "/",
        0x110 => "Mouse Left",
        0x111 => "Mouse Right",
        0x112 => "Mouse Middle",
        0x113 => "Mouse 4",
        0x114 => "Mouse 5",
        0x115 => "Mouse Forward",
        0x116 => "Mouse Back",
        0x117 => "Mouse Task",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_string();
    }
    let letters = [
        (16, "Q"), (17, "W"), (18, "E"), (19, "R"), (20, "T"), (21, "Y"), (22, "U"), (23, "I"), (24, "O"), (25, "P"),
        (30, "A"), (31, "S"), (32, "D"), (33, "F"), (34, "G"), (35, "H"), (36, "J"), (37, "K"), (38, "L"),
        (44, "Z"), (45, "X"), (46, "C"), (47, "V"), (48, "B"), (49, "N"), (50, "M"),
    ];
    if let Some((_, name)) = letters.iter().find(|(c, _)| *c == code) {
        return name.to_string();
    }
    match code {
        2..=10 => (code - 1).to_string(),
        11 => "0".to_string(),
        59..=68 => format!("F{}", code - 58),
        87 => "F11".to_string(),
        88 => "F12".to_string(),
        _ => format!("Key {code}"),
    }
}
