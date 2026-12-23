//! Settings, kept in %APPDATA%\MacShell\settings.json.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Conf {
    pub hide_taskbar: bool,
    /// 0 auto, 1 on, 2 off
    pub eco: u32,
    pub accent: u32,
    pub tint: f32,
    pub dock: bool,
    pub dock_size: f32,
    pub dock_mag: f32,
    pub dock_zoom: bool,
    pub dock_autohide: bool,
    pub dock_running: bool,
    pub pins: Option<Vec<String>>,
    pub h24: bool,
    /// the bar takes the colour of a maximised window
    pub bar_adapt: bool,
    pub bar_date: bool,
    pub bar_media: bool,
    pub bar_vol: bool,
    pub bar_net: bool,
    pub bar_lang: bool,
    pub bar_bell: bool,
    pub cc_media: bool,
    pub cc_bt: bool,
    pub cc_bright: bool,
    pub cc_round: bool,
    pub w_weather: bool,
    pub w_calendar: bool,
    pub w_clock: bool,
    pub w_player: bool,
    /// widget places in DIP; None = the default place
    pub wpos: [Option<(f32, f32)>; 4],
    pub city: String,
    pub fahrenheit: bool,
    pub lock_style: u32,
    pub lock_color: u32,
    pub lock_scale: f32,
    pub lock_glass: bool,
    pub lock_album: bool,
    pub lock_top: bool,
    pub lock_short_date: bool,
    /// minutes without input before the lock screen shows by itself, 0 = never
    pub lock_idle: f32,
    pub clip: bool,
    pub wall_dir: String,
}

impl Default for Conf {
    fn default() -> Self {
        Conf {
            hide_taskbar: true, eco: 0, accent: 0, tint: 0.30,
            dock: true, dock_size: 48.0, dock_mag: 1.5, dock_zoom: true, dock_autohide: false, dock_running: true, pins: None,
            h24: true, bar_adapt: true, bar_date: true, bar_media: true, bar_vol: true, bar_net: true, bar_lang: true, bar_bell: true,
            cc_media: true, cc_bt: true, cc_bright: true, cc_round: true,
            w_weather: true, w_calendar: true, w_clock: true, w_player: true, wpos: [None; 4],
            city: String::new(), fahrenheit: false,
            lock_style: 0, lock_color: 0, lock_scale: 1.0, lock_glass: false, lock_album: true, lock_top: false,
            lock_short_date: false, lock_idle: 0.0, clip: true, wall_dir: String::new(),
        }
    }
}

pub fn dir() -> PathBuf {
    let d = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MacShell");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn load() -> Conf {
    let f = dir().join("settings.json");
    match std::fs::read_to_string(&f) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_else(|_| {
            // keep the damaged file instead of silently overwriting it
            let _ = std::fs::rename(&f, dir().join("settings.broken.json"));
            Conf::default()
        }),
        Err(_) => Conf::default(),
    }
}

pub fn save(c: &Conf) {
    if let Ok(s) = serde_json::to_string_pretty(c) {
        let tmp = dir().join("settings.tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, dir().join("settings.json"));
        }
    }
}
