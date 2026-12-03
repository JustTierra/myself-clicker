use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Toggle,
    Hold,
    Always,
}

impl Mode {
    fn id(self) -> &'static str {
        match self {
            Mode::Toggle => "toggle",
            Mode::Hold => "hold",
            Mode::Always => "always",
        }
    }

    fn parse(text: &str) -> Mode {
        match text {
            "hold" => Mode::Hold,
            "always" => Mode::Always,
            _ => Mode::Toggle,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pattern {
    Normal,
    Butterfly,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub left_enabled: bool,
    pub left_cps: f32,
    pub pattern: Pattern,
    pub randomize: bool,
    pub exhaust: bool,
    pub weapon_only: bool,
    pub weapon_slots: u16,
    pub inventory: bool,
    pub inventory_randomize: bool,
    pub bind: u16,
    pub mode: Mode,
    pub show_status: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            left_enabled: true,
            left_cps: 13.0,
            pattern: Pattern::Normal,
            randomize: true,
            exhaust: true,
            weapon_only: false,
            weapon_slots: 0b1,
            inventory: false,
            inventory_randomize: true,
            bind: 0,
            mode: Mode::Toggle,
            show_status: false,
        }
    }
}

impl Config {
    pub fn to_text(&self) -> String {
        let lines = [
            format!("left_enabled={}", self.left_enabled),
            format!("left_cps={}", self.left_cps),
            format!("pattern={}", if self.pattern == Pattern::Butterfly { "butterfly" } else { "normal" }),
            format!("randomize={}", self.randomize),
            format!("exhaust={}", self.exhaust),
            format!("weapon_only={}", self.weapon_only),
            format!("weapon_slots={}", self.weapon_slots),
            format!("inventory={}", self.inventory),
            format!("inventory_randomize={}", self.inventory_randomize),
            format!("bind={}", self.bind),
            format!("mode={}", self.mode.id()),
            format!("show_status={}", self.show_status),
        ];
        lines.join("\n") + "\n"
    }

    pub fn from_text(text: &str) -> Config {
        let mut config = Config::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let flag = value == "true";
            match key.trim() {
                "left_enabled" => config.left_enabled = flag,
                "left_cps" => config.left_cps = value.parse().unwrap_or(config.left_cps),
                "pattern" => config.pattern = if value == "butterfly" { Pattern::Butterfly } else { Pattern::Normal },
                "randomize" => config.randomize = flag,
                "exhaust" => config.exhaust = flag,
                "weapon_only" => config.weapon_only = flag,
                "weapon_slots" => config.weapon_slots = value.parse::<u16>().map(|v| v & 0x1ff).unwrap_or(config.weapon_slots),
                "inventory" => config.inventory = flag,
                "inventory_randomize" => config.inventory_randomize = flag,
                "bind" => config.bind = value.parse().unwrap_or(0),
                "mode" => config.mode = Mode::parse(value),
                "show_status" => config.show_status = flag,
                _ => {}
            }
        }
        config.clamp();
        config
    }

    pub fn clamp(&mut self) {
        self.left_cps = self.left_cps.clamp(1.0, 30.0);
    }
}

pub fn directory() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("myselfclicker")
}

fn profiles() -> PathBuf {
    directory().join("configs")
}

pub fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .take(24)
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn load_current() -> Config {
    fs::read_to_string(directory().join("current.cfg")).map(|t| Config::from_text(&t)).unwrap_or_default()
}

pub fn save_current(config: &Config) {
    let _ = fs::create_dir_all(directory());
    let _ = fs::write(directory().join("current.cfg"), config.to_text());
}

pub fn list() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(profiles())
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".cfg")).map(String::from))
                .collect()
        })
        .unwrap_or_default();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

pub fn save(name: &str, config: &Config) -> bool {
    let name = clean_name(name);
    if name.is_empty() {
        return false;
    }
    fs::create_dir_all(profiles()).is_ok() && fs::write(profiles().join(format!("{name}.cfg")), config.to_text()).is_ok()
}

pub fn load(name: &str) -> Option<Config> {
    fs::read_to_string(profiles().join(format!("{}.cfg", clean_name(name)))).ok().map(|t| Config::from_text(&t))
}

pub fn delete(name: &str) {
    let _ = fs::remove_file(profiles().join(format!("{}.cfg", clean_name(name))));
}
