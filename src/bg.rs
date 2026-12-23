//! Background threads. They sleep until Windows reports a change and hand the result to the window thread.
use crate::glass::Img;
use crate::sys;
use serde_json::Value;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Bg {
    Media(Media),
    Art(String, Option<Img>),
    Vol(f32, bool),
    Bright(Option<f32>),
    Weather(Wx),
    Lyrics(String, Vec<(f64, String)>),
    Net(sys::Net),
    Apps(Vec<(String, String)>),
    Files(Vec<String>),
    Icon(String, Option<Img>),
    Wall { path: String, soft: Img, half: Img },
    Thumb(String, Option<Img>),
    Notes(Option<Vec<Note>>),
}
static BOX: Mutex<Vec<Bg>> = Mutex::new(vec![]);
pub static HUB: OnceLock<isize> = OnceLock::new();

pub fn post(b: Bg) {
    if let Ok(mut v) = BOX.lock() {
        v.push(b);
    }
    if let Some(h) = HUB.get() {
        unsafe {
            let _ = PostMessageW(Some(sys::hw(*h)), WM_APP + 1, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn take() -> Vec<Bg> {
    BOX.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
}
/// One short job on its own thread.
pub fn job(f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
        sys::com();
        f()
    });
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

// ───────────── now playing

#[derive(Clone, Default)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub pos: f64,
    pub dur: f64,
    pub at: i64,
    pub seek: bool,
}
impl Media {
    pub fn key(&self) -> String {
        format!("{}\u{1}{}\u{1}{}", self.title, self.artist, self.album)
    }
    pub fn now(&self) -> f64 {
        let p = if self.playing { self.pos + (now_ms() - self.at) as f64 / 1000.0 } else { self.pos };
        if self.dur > 0.0 { p.clamp(0.0, self.dur) } else { p.max(0.0) }
    }
}

pub enum Cmd {
    Refresh,
    Again,
    Toggle,
    Next,
    Prev,
    Seek(f64),
}
static MEDIA: OnceLock<Sender<Cmd>> = OnceLock::new();
pub fn media(c: Cmd) {
    if let Some(t) = MEDIA.get() {
        let _ = t.send(c);
    }
}

pub fn start_media() {
    let (tx, rx) = channel();
    let _ = MEDIA.set(tx);
    job(move || {
        let mut m = None;
        for _ in 0..20 {
            m = Manager::RequestAsync().and_then(|o| o.join()).ok();
            if m.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_secs(3));
        }
        let Some(mgr) = m else { return };
        let _ = mgr.CurrentSessionChanged(&TypedEventHandler::new(|_, _| {
            media(Cmd::Again);
            Ok(())
        }));
        fn poke<A: windows_core::RuntimeType + 'static>() -> TypedEventHandler<Session, A> {
            TypedEventHandler::new(|_, _| {
                media(Cmd::Refresh);
                Ok(())
            })
        }
        let mut sub: Option<(Session, [i64; 3])> = None;
        let subscribe = |sub: &mut Option<(Session, [i64; 3])>| {
            if let Some((s, t)) = sub.take() {
                let _ = s.RemoveMediaPropertiesChanged(t[0]);
                let _ = s.RemovePlaybackInfoChanged(t[1]);
                let _ = s.RemoveTimelinePropertiesChanged(t[2]);
            }
            *sub = mgr.GetCurrentSession().ok().and_then(|s| {
                let t = [s.MediaPropertiesChanged(&poke()).ok()?, s.PlaybackInfoChanged(&poke()).ok()?, s.TimelinePropertiesChanged(&poke()).ok()?];
                Some((s, t))
            });
        };
        subscribe(&mut sub);
        let (mut key, mut art, mut last) = (String::new(), false, Media::default());
        loop {
            let mut m = Media::default();
            let mut props = None;
            if let Ok(s) = mgr.GetCurrentSession() {
                props = s.TryGetMediaPropertiesAsync().and_then(|o| o.join()).ok();
                if let Some(p) = &props {
                    m.title = p.Title().map(|h| h.to_string()).unwrap_or_default();
                    m.artist = p.Artist().map(|h| h.to_string()).unwrap_or_default();
                    m.album = p.AlbumTitle().map(|h| h.to_string()).unwrap_or_default();
                }
                if let Ok(i) = s.GetPlaybackInfo() {
                    m.playing = i.PlaybackStatus().map(|x| x == Status::Playing).unwrap_or(false);
                    m.seek = i.Controls().and_then(|c| c.IsPlaybackPositionEnabled()).unwrap_or(false);
                }
                m.at = now_ms();
                if let Ok(t) = s.GetTimelineProperties() {
                    let f = |x: windows_core::Result<windows::Foundation::TimeSpan>| x.map(|t| t.Duration).unwrap_or(0) as f64 / 1e7;
                    let a = f(t.StartTime());
                    m.dur = (f(t.EndTime()) - a).max(0.0);
                    m.pos = f(t.Position()) - a;
                    let ms = t.LastUpdatedTime().map(|u| (u.UniversalTime - 116_444_736_000_000_000) / 10_000).unwrap_or(0);
                    if ms > 0 && ms <= m.at + 1000 {
                        m.at = ms;
                    }
                }
            }
            let k = m.key();
            let changed = k != key;
            if changed || last.playing != m.playing || (last.now() - m.now()).abs() > 1.0 || last.dur != m.dur {
                post(Bg::Media(m.clone()));
            }
            last = m.clone();
            if (changed || !art) && !m.title.is_empty() {
                let i = props.as_ref().and_then(read_art);
                art = i.is_some();
                if art || changed {
                    post(Bg::Art(k.clone(), i));
                }
            }
            if changed && !m.title.is_empty() {
                let (m, k) = (m.clone(), k.clone());
                job(move || post(Bg::Lyrics(k, lyrics(&m))));
            }
            key = k;
            // some players never report the position, so look now and then while music plays
            let mut c = match rx.recv_timeout(Duration::from_secs(if m.playing { 5 } else { 120 })) {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => Cmd::Refresh,
                Err(_) => return,
            };
            let mut waited = false;
            loop {
                let s = mgr.GetCurrentSession();
                match (c, s) {
                    (Cmd::Again, _) => subscribe(&mut sub),
                    (Cmd::Toggle, Ok(s)) => drop(s.TryTogglePlayPauseAsync().and_then(|o| o.join())),
                    (Cmd::Next, Ok(s)) => drop(s.TrySkipNextAsync().and_then(|o| o.join())),
                    (Cmd::Prev, Ok(s)) => drop(s.TrySkipPreviousAsync().and_then(|o| o.join())),
                    (Cmd::Seek(v), Ok(s)) => {
                        let a = s.GetTimelineProperties().and_then(|t| t.StartTime()).map(|t| t.Duration).unwrap_or(0);
                        drop(s.TryChangePlaybackPositionAsync(a + (v * 1e7) as i64).and_then(|o| o.join()))
                    }
                    _ => {}
                }
                if !waited {
                    // players send bursts of events; read once for all of them
                    std::thread::sleep(Duration::from_millis(70));
                    waited = true;
                }
                match rx.try_recv() {
                    Ok(n) => c = n,
                    Err(_) => break,
                }
            }
        }
    });
}

fn read_art(p: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Img> {
    let s = p.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()? as u32;
    if n == 0 || n > 8_000_000 {
        return None;
    }
    let rd = windows::Storage::Streams::DataReader::CreateDataReader(&s).ok()?;
    rd.LoadAsync(n).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b).ok()?;
    let i = sys::decode(&b, 640)?;
    let side = i.w.min(i.h);
    Some(if i.w == i.h { i } else { i.cover(side, side) })
}

// ───────────── volume

fn endpoint() -> windows_core::Result<(IAudioEndpointVolume, String)> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let d = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let p = d.GetId()?;
        let id = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        Ok((d.Activate(CLSCTX_ALL, None)?, id))
    }
}
#[windows_core::implement(IAudioEndpointVolumeCallback)]
struct OnVol;
impl IAudioEndpointVolumeCallback_Impl for OnVol_Impl {
    fn OnNotify(&self, d: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows_core::Result<()> {
        if let Some(d) = unsafe { d.as_ref() } {
            post(Bg::Vol(d.fMasterVolume, d.bMuted.as_bool()));
        }
        Ok(())
    }
}
/// None toggles the mute.
static VOL: OnceLock<Sender<Option<f32>>> = OnceLock::new();
pub fn volume(v: Option<f32>) {
    if let Some(t) = VOL.get() {
        let _ = t.send(v);
    }
}
pub fn start_volume() {
    let (tx, rx) = channel::<Option<f32>>();
    let _ = VOL.set(tx);
    job(move || {
        let cb: IAudioEndpointVolumeCallback = OnVol.into();
        let mut cur: Option<(IAudioEndpointVolume, String)> = None;
        loop {
            // the default output may have changed (headphones)
            if let Ok(n) = endpoint() {
                if cur.as_ref().map(|c| c.1 != n.1).unwrap_or(true) {
                    unsafe {
                        if let Some(o) = cur.take() {
                            let _ = o.0.UnregisterControlChangeNotify(&cb);
                        }
                        let _ = n.0.RegisterControlChangeNotify(&cb);
                        post(Bg::Vol(n.0.GetMasterVolumeLevelScalar().unwrap_or(0.0), n.0.GetMute().map(|b| b.as_bool()).unwrap_or(false)));
                    }
                    cur = Some(n);
                }
            }
            match rx.recv_timeout(Duration::from_secs(15)) {
                Ok(mut v) => {
                    while let Ok(n) = rx.try_recv() {
                        v = n;
                    }
                    if let Some((e, _)) = &cur {
                        unsafe {
                            match v {
                                Some(l) => {
                                    let _ = e.SetMasterVolumeLevelScalar(l.clamp(0.0, 1.0), std::ptr::null());
                                    let _ = e.SetMute(l <= 0.0, std::ptr::null());
                                }
                                None => {
                                    let m = e.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                                    let _ = e.SetMute(!m, std::ptr::null());
                                }
                            }
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        }
    });
}

static BRIGHT: OnceLock<Sender<f32>> = OnceLock::new();
/// Monitors answer slowly, so while the slider moves only the newest value is sent.
pub fn bright(v: f32) {
    let t = BRIGHT.get_or_init(|| {
        let (tx, rx) = channel::<f32>();
        job(move || {
            while let Ok(mut v) = rx.recv() {
                while let Ok(n) = rx.try_recv() {
                    v = n;
                }
                sys::brightness(Some(v));
            }
        });
        tx
    });
    let _ = t.send(v);
}

static ICONS: OnceLock<Sender<(String, i32)>> = OnceLock::new();
pub fn icon(key: String, size: i32) {
    let t = ICONS.get_or_init(|| {
        let (tx, rx) = channel::<(String, i32)>();
        job(move || {
            while let Ok((k, s)) = rx.recv() {
                let i = sys::icon(&k, s);
                post(Bg::Icon(k, i));
            }
        });
        tx
    });
    let _ = t.send((key, size));
}

// ───────────── internet

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(12)).user_agent("MacShellWin/0.1").build()
}

#[derive(Clone, Default)]
pub struct Wx {
    pub city: String,
    pub temp: i32,
    pub hi: i32,
    pub lo: i32,
    pub code: i32,
    pub day: bool,
    /// hour, temperature, code, daylight
    pub hours: Vec<(u32, i32, i32, bool)>,
}
static WX: OnceLock<Sender<(String, bool)>> = OnceLock::new();
pub fn start_weather(city: String, f: bool) {
    if let Some(t) = WX.get() {
        let _ = t.send((city, f));
        return;
    }
    let (tx, rx) = channel();
    let _ = WX.set(tx);
    job(move || {
        let mut q = (city, f);
        loop {
            let got = weather(&q.0, q.1);
            let wait = if got.is_some() { 1800 } else { 90 };
            if let Some(w) = got {
                post(Bg::Weather(w));
            }
            match rx.recv_timeout(Duration::from_secs(wait)) {
                Ok(n) => {
                    q = n;
                    // typing a city: wait for the last letter
                    while let Ok(n) = rx.recv_timeout(Duration::from_millis(800)) {
                        q = n;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        }
    });
}
fn weather(city: &str, f: bool) -> Option<Wx> {
    let a = agent();
    let (lat, lon, name) = if city.trim().is_empty() {
        let v: Value = a.get("http://ip-api.com/json/?fields=lat,lon,city&lang=ru").call().ok()?.into_json().ok()?;
        (v["lat"].as_f64()?, v["lon"].as_f64()?, v["city"].as_str()?.to_string())
    } else {
        let v: Value = a.get("https://geocoding-api.open-meteo.com/v1/search").query("name", city.trim()).query("count", "1").query("language", "ru").call().ok()?.into_json().ok()?;
        let r = v["results"].get(0)?;
        (r["latitude"].as_f64()?, r["longitude"].as_f64()?, r["name"].as_str()?.to_string())
    };
    let mut q = a
        .get("https://api.open-meteo.com/v1/forecast")
        .query("latitude", &lat.to_string())
        .query("longitude", &lon.to_string())
        .query("current", "temperature_2m,weather_code,is_day")
        .query("daily", "temperature_2m_max,temperature_2m_min")
        .query("hourly", "temperature_2m,weather_code,is_day")
        .query("forecast_days", "2")
        .query("timezone", "auto");
    if f {
        q = q.query("temperature_unit", "fahrenheit");
    }
    let v: Value = q.call().ok()?.into_json().ok()?;
    let n = |x: &Value| x.as_f64().unwrap_or(0.0).round() as i32;
    let (c, h) = (&v["current"], &v["hourly"]);
    let now = c["time"].as_str().unwrap_or("");
    let times = h["time"].as_array()?;
    let s = times.iter().position(|t| t.as_str().unwrap_or("") > now).unwrap_or(0);
    let hours = (s..(s + 6).min(times.len()))
        .map(|i| {
            let t = times[i].as_str().unwrap_or("");
            (t.get(11..13).and_then(|x| x.parse().ok()).unwrap_or(0), n(&h["temperature_2m"][i]), n(&h["weather_code"][i]), n(&h["is_day"][i]) == 1)
        })
        .collect();
    Some(Wx {
        city: name, temp: n(&c["temperature_2m"]), code: n(&c["weather_code"]), day: n(&c["is_day"]) == 1,
        hi: n(&v["daily"]["temperature_2m_max"][0]), lo: n(&v["daily"]["temperature_2m_min"][0]), hours,
    })
}

/// Timed lyrics from LRCLIB, kept on disk.
fn lyrics(m: &Media) -> Vec<(f64, String)> {
    let (artist, title) = clean(&m.title, &m.artist);
    if title.is_empty() {
        return vec![];
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for b in format!("{artist}\u{1}{title}").to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    let dir = crate::conf::dir().join("lyrics");
    let file = dir.join(format!("{h:016x}.lrc"));
    let old = std::fs::read_to_string(&file).ok();
    // an empty file means "none were found"; ask again after a day
    let stale = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|e| e.as_secs() > 86_400).unwrap_or(true);
    let text = match old {
        Some(s) if !s.is_empty() || !stale => s,
        _ => {
            let a = agent();
            let get = |u: ureq::Request| -> Result<Value, bool> {
                match u.call() {
                    Ok(r) => r.into_json().map_err(|_| false),
                    Err(ureq::Error::Status(404, _)) => Err(true),
                    Err(_) => Err(false),
                }
            };
            let best = |v: &Value| -> Option<String> {
                v.as_array()?
                    .iter()
                    .filter(|x| x["syncedLyrics"].is_string())
                    .min_by_key(|x| ((x["duration"].as_f64().unwrap_or(0.0) - m.dur).abs() * 10.0) as i64)
                    .and_then(|x| x["syncedLyrics"].as_str().map(String::from))
            };
            let one = get(a.get("https://lrclib.net/api/get").query("track_name", &title).query("artist_name", &artist).query("duration", &(m.dur.round() as i64).to_string()));
            let mut s = one.as_ref().ok().and_then(|v| v["syncedLyrics"].as_str().map(String::from));
            let mut asked = true;
            if s.is_none() {
                match get(a.get("https://lrclib.net/api/search").query("track_name", &title).query("artist_name", &artist)) {
                    Ok(v) => s = best(&v),
                    Err(_) => asked = false,
                }
            }
            let s = s.unwrap_or_default();
            if asked || !s.is_empty() {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(&file, &s);
            }
            s
        }
    };
    lrc(&text)
}
pub fn lrc(s: &str) -> Vec<(f64, String)> {
    let mut v = vec![];
    for l in s.lines() {
        let mut rest = l.trim();
        let mut times = vec![];
        while let Some(e) = rest.strip_prefix('[').and_then(|x| x.find(']')) {
            if let Some((m, s)) = rest[1..=e].split_once(':') {
                if let (Ok(m), Ok(s)) = (m.parse::<f64>(), s.parse::<f64>()) {
                    times.push(m * 60.0 + s);
                }
            }
            rest = &rest[e + 2..];
        }
        for t in times {
            v.push((t, if rest.trim().is_empty() { "♪".into() } else { rest.trim().to_string() }));
        }
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}
/// "Artist - Title (Official Video)" → ("Artist", "Title")
pub fn clean(title: &str, artist: &str) -> (String, String) {
    let mut t = title.to_string();
    for (o, c) in [('(', ')'), ('[', ']')] {
        while let Some(a) = t.find(o) {
            let Some(b) = t[a..].find(c) else { break };
            let i = t[a..a + b].to_lowercase();
            if !["official", "video", "audio", "lyric", "hd", "4k", "visualizer", "клип", "премьера", "feat", "ft."].iter().any(|w| i.contains(w)) {
                break;
            }
            t.replace_range(a..a + b + 1, "");
        }
    }
    let mut a = artist.trim().trim_end_matches(" - Topic").trim().to_string();
    let video = a.is_empty() || a.to_lowercase().contains("vevo") || t.to_lowercase().starts_with(&a.to_lowercase());
    if let (true, Some((l, r))) = (video, t.split_once(" - ").or_else(|| t.split_once(" — "))) {
        a = l.trim().to_string();
        t = r.to_string();
    }
    let main = a.split([',', '&']).next().unwrap_or("").split(" feat").next().unwrap_or("").trim().to_string();
    (main, t.trim().to_string())
}

// ───────────── notifications

#[derive(Clone)]
pub struct Note {
    pub app: String,
    pub title: String,
    pub body: String,
    pub mins: i64,
}
/// Reads the Windows notification list once. None: Windows does not allow it.
pub fn notes() -> Option<Vec<Note>> {
    use windows::UI::Notifications::Management::*;
    use windows::UI::Notifications::*;
    let l = UserNotificationListener::Current().ok()?;
    if l.GetAccessStatus().ok()? != UserNotificationListenerAccessStatus::Allowed {
        return None;
    }
    let list = l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|o| o.join()).ok()?;
    let mut v = vec![];
    for n in list {
        let app = n.AppInfo().and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName()).map(|h| h.to_string()).unwrap_or_default();
        let t: Vec<String> = n
            .Notification()
            .and_then(|x| x.Visual())
            .and_then(|x| x.GetBinding(&KnownNotificationBindings::ToastGeneric()?))
            .and_then(|b| b.GetTextElements())
            .map(|e| e.into_iter().filter_map(|x| x.Text().ok().map(|h| h.to_string())).collect())
            .unwrap_or_default();
        let ms = n.CreationTime().map(|t| (t.UniversalTime - 116_444_736_000_000_000) / 10_000).unwrap_or(0);
        v.push(Note { app, title: t.first().cloned().unwrap_or_default(), body: t.get(1..).map(|x| x.join(" ")).unwrap_or_default(), mins: ((now_ms() - ms) / 60_000).max(0) });
    }
    v.sort_by_key(|n| n.mins);
    Some(v)
}
pub fn notes_allow() {
    use windows::UI::Notifications::Management::*;
    let _ = UserNotificationListener::Current().and_then(|l| l.RequestAccessAsync()).and_then(|o| o.join());
}

pub fn load_wall(path: String, sw: usize, sh: usize) {
    job(move || {
        let i = sys::load(&path, sw.max(sh) as u32 * 2).unwrap_or_else(|| Img { w: 2, h: 2, px: [70, 50, 40, 255].repeat(4) });
        let full = i.cover(sw, sh);
        let mut half = full.cover(sw / 2, sh / 2);
        let mut soft = full.cover(sw / 8, sh / 8);
        half.blur(2);
        soft.blur(5);
        post(Bg::Wall { path, soft, half });
    });
}
