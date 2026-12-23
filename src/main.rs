//! MacShell for Windows. One window thread: messages are queued, then the state changes, then only the
//! windows that changed are drawn. While nothing changes the thread sleeps.
#![windows_subsystem = "windows"]
mod bg;
mod conf;
mod dock;
mod gfx;
mod glass;
mod lock;
mod panels;
mod prefs;
mod spot;
mod sys;
mod widgets;

use bg::*;
use conf::Conf;
use gfx::*;
use glass::{Back, Img};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum K {
    Bar,
    Dock,
    /// invisible window that takes the mouse for the dock
    DockIn,
    Cc,
    Spot,
    Menu,
    Notes,
    Lock,
    Prefs,
    Wid(usize),
}

type Flag = fn(&mut Conf) -> &mut bool;
type Num = fn(&mut Conf) -> &mut f32;
type Pick = fn(&mut Conf) -> &mut u32;

#[derive(Clone)]
pub enum Act {
    Nothing,
    Open(K),
    LogoMenu,
    AppMenu,
    WinMenu,
    PowerMenu,
    Peek,
    Layout,
    Url(&'static str),
    // music and sliders
    Toggle,
    Next,
    Prev,
    Seek,
    Volume,
    Mute,
    Bright,
    Lyrics,
    // control center
    Wifi,
    Bt,
    Dark,
    Awake,
    Eco,
    Shot,
    // system
    LockShow,
    LockWindows,
    Sleep,
    Restart,
    Shutdown,
    Quit,
    ShellRestart,
    // dock and windows
    Dock(usize),
    Win(isize),
    WinShow(isize, i32),
    WinTile(isize, [f32; 4]),
    CloseWin(isize),
    CloseAll(String),
    HideOthers(isize),
    Run(String),
    Pin(String),
    Unpin(String),
    Reveal(String),
    TrashEmpty,
    Item(usize),
    // spotlight
    Tab(usize),
    Row(usize),
    // settings
    Page(usize),
    PrefDrag,
    Flag(Flag),
    Num(Num, f32, f32),
    Pick(Pick, u32),
    Wall(String),
    City,
    Autostart,
    Allow,
    CloseMe,
    Drag,
    // lock screen
    Cover,
    LockCard,
    Unlock,
}

pub struct Win {
    pub hwnd: HWND,
    pub s: Option<Surface>,
    pub x: i32,
    pub y: i32,
    pub pw: i32,
    pub ph: i32,
    pub hits: Vec<(R, Act)>,
    pub mouse: (f32, f32),
    hot: Option<R>,
    pub dirty: bool,
    snap: Option<Rc<Back>>,
    pub scroll: f32,
    closing: Option<Instant>,
}

pub struct Anim {
    pub v: f32,
    pub to: f32,
}
impl Anim {
    fn at(v: f32) -> Anim {
        Anim { v, to: v }
    }
    fn step(&mut self, dt: f32, fast: bool) -> bool {
        if self.v == self.to {
            return false;
        }
        self.v += (self.to - self.v) * (1.0 - (-dt * 13.0).exp());
        if fast || (self.to - self.v).abs() < 0.002 {
            self.v = self.to;
        }
        true
    }
}

pub struct MenuItem {
    pub text: String,
    pub icon: char,
    pub act: Option<Act>,
}
pub fn mi(text: &str, icon: char, act: Act) -> MenuItem {
    MenuItem { text: text.into(), icon, act: Some(act) }
}
pub fn sep() -> MenuItem {
    MenuItem { text: String::new(), icon: ' ', act: None }
}

pub struct App {
    pub g: Rc<Gfx>,
    pub conf: Conf,
    save_at: Option<Instant>,
    pub wins: HashMap<K, Win>,
    hub: HWND,
    pub sw: i32,
    pub sh: i32,
    pub weak: bool,
    pub wall: Rc<Back>,
    pub wall_soft: Option<ID2D1Bitmap1>,
    pub wall_half: Option<ID2D1Bitmap1>,
    pub wall_path: String,
    pub media: Media,
    pub art: Option<ID2D1Bitmap1>,
    pub art_soft: Option<ID2D1Bitmap1>,
    /// the blurred cover as a background for glass
    pub art_back: Option<Rc<Back>>,
    pub art_col: Rgba,
    art_key: String,
    pub lyrics: Vec<(f64, String)>,
    pub line: Anim,
    pub w_lyrics: Anim,
    pub vol: f32,
    pub mute: bool,
    pub bright: Option<f32>,
    pub net: sys::Net,
    pub wx: Option<Wx>,
    pub notes: Option<Vec<Note>>,
    pub dark: bool,
    pub awake: bool,
    pub layout: String,
    pub battery: Option<(u8, bool)>,
    /// colour of the bar now and where it goes; alpha 0 is the clear bar
    pub bar_col: Rgba,
    bar_to: Rgba,
    bar_win: isize,
    bar_n: u32,
    pub minute: u16,
    pub active: Option<sys::Task>,
    pub active_name: String,
    names: RefCell<HashMap<String, String>>,
    pub icons: RefCell<HashMap<String, Option<ID2D1Bitmap1>>>,
    pub thumbs: RefCell<HashMap<String, Option<ID2D1Bitmap1>>>,
    pub dock: dock::Dock,
    pub spot: spot::Spot,
    pub menu: Vec<MenuItem>,
    pub lock: lock::Lock,
    pub prefs: prefs::Prefs,
    pressed: Option<(K, R, Act)>,
    grab: (i32, i32),
    peek: Option<Instant>,
    hidden: bool,
    timer: u32,
    paste: Option<Instant>,
    hotkey: &'static str,
}

struct Ev(HWND, u32, usize, isize);
thread_local!(static QUEUE: RefCell<Vec<Ev>> = const { RefCell::new(vec![]) });

const WM_MOUSELEAVE: u32 = 0x02A3;
const BOTTOM: usize = 0x424f5454; // window data mark: keep this window on the desktop

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let push = || QUEUE.with(|q| if let Ok(mut q) = q.try_borrow_mut() { q.push(Ev(h, m, w.0, l.0)) });
    match m {
        WM_MOUSEACTIVATE => {
            if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 {
                return LRESULT(MA_NOACTIVATE as isize);
            }
        }
        WM_WINDOWPOSCHANGING if GetWindowLongPtrW(h, GWLP_USERDATA) as usize == BOTTOM => {
            let p = &mut *(l.0 as *mut WINDOWPOS);
            p.hwndInsertAfter = HWND_BOTTOM;
            p.flags &= !SWP_NOZORDER;
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE | WM_QUERYENDSESSION => {
            push();
            return LRESULT(1);
        }
        WM_ENDSESSION => {
            if w.0 != 0 {
                sys::taskbar_restore();
            }
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEWHEEL | WM_MOUSELEAVE | WM_ACTIVATE | WM_KEYDOWN | WM_CHAR | WM_TIMER
        | WM_HOTKEY | WM_CLIPBOARDUPDATE | WM_DISPLAYCHANGE | WM_CAPTURECHANGED => push(),
        WM_SETTINGCHANGE if w.0 == SPI_SETDESKWALLPAPER.0 as usize => push(),
        WM_SYSKEYDOWN if w.0 != VK_F4.0 as usize => return LRESULT(0),
        _ if m >= WM_APP => push(),
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

const CLASS: PCWSTR = w!("MacShellPanel");
const HUB_CLASS: PCWSTR = w!("MacShellHub");

fn make(class: PCWSTR, ex: WINDOW_EX_STYLE, x: i32, y: i32, w: i32, h: i32) -> HWND {
    unsafe {
        let i = GetModuleHandleW(None).unwrap_or_default();
        CreateWindowExW(ex, class, w!("MacShell"), WS_POPUP, x, y, w, h, None, None, Some(i.into()), None).unwrap_or_default()
    }
}

/// In front of everything, also when Windows does not let us take the keyboard.
pub fn raise(h: HWND, stay: bool) {
    unsafe {
        let f = SWP_NOMOVE | SWP_NOSIZE;
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, f);
        if !stay {
            let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, f);
        }
        let _ = SetForegroundWindow(h);
    }
}

/// Starts this program again, for a changed screen or a lost video device.
fn relaunch() -> ! {
    let _ = std::process::Command::new(std::env::current_exe().unwrap_or_default()).arg("--again").spawn();
    std::process::exit(0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = args.first().map(|s| s.as_str()).unwrap_or("");
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if arg == "--watch" {
            // puts the taskbar back if the shell was killed
            if let Some(p) = args.get(1).and_then(|p| p.parse().ok()).and_then(|p| OpenProcess(PROCESS_SYNCHRONIZE, false, p).ok()) {
                WaitForSingleObject(p, INFINITE);
                std::thread::sleep(Duration::from_millis(1500));
                if FindWindowW(HUB_CLASS, None).is_err() {
                    sys::taskbar_restore();
                    sys::taskbar_show();
                }
            }
            return;
        }
        if arg == "--restore" {
            sys::taskbar_restore();
            return;
        }
        if arg == "--again" {
            for _ in 0..40 {
                if FindWindowW(HUB_CLASS, None).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // already running: pass the wish on
        if let Ok(h) = FindWindowW(HUB_CLASS, None) {
            let page = args.get(1).and_then(|s| s.parse::<isize>().ok()).unwrap_or(0);
            let code = match arg {
                "cc" => 1,
                "spot" => 2,
                "lock" => 3,
                "notes" => 4,
                "quit" => 5,
                _ => 0,
            };
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = PostMessageW(Some(h), WM_APP + 2, WPARAM(code), LPARAM(page));
            return;
        }
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |i| {
            sys::taskbar_restore();
            let _ = std::fs::write(conf::dir().join("crash.txt"), i.to_string());
            hook(i)
        }));
        let _ = std::process::Command::new(std::env::current_exe().unwrap_or_default()).args(["--watch", &std::process::id().to_string()]).spawn();
        let inst = GetModuleHandleW(None).unwrap_or_default();
        for c in [CLASS, HUB_CLASS] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: c, ..Default::default() });
        }
        run();
    }
}

fn run() {
    let scale = unsafe { GetDpiForSystem() } as f32 / 96.0;
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let g = match Gfx::new(scale) {
        Ok(g) => Rc::new(g),
        Err(e) => {
            let _ = std::fs::write(conf::dir().join("crash.txt"), format!("graphics: {e}"));
            return;
        }
    };
    let mut mem = windows::Win32::System::SystemInformation::MEMORYSTATUSEX { dwLength: 64, ..Default::default() };
    unsafe {
        let _ = windows::Win32::System::SystemInformation::GlobalMemoryStatusEx(&mut mem);
    }
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let mut conf = conf::load();
    if conf.pins.is_none() {
        conf.pins = Some(sys::taskbar_pins());
    }
    conf::save(&conf);
    let hub = make(HUB_CLASS, WS_EX_TOOLWINDOW, 0, 0, 1, 1);
    let _ = HUB.set(hub.0 as isize);
    let mut a = App {
        weak: g.software || cores <= 2 || mem.ullTotalPhys < 4_400_000_000,
        g, conf, save_at: None, wins: HashMap::new(), hub, sw, sh,
        wall: Rc::new(Back { img: Img { w: 2, h: 2, px: [70, 50, 40, 255].repeat(4) }, ox: 0.0, oy: 0.0, scale: 0.001 }),
        wall_soft: None, wall_half: None, wall_path: String::new(),
        media: Media::default(), art: None, art_soft: None, art_back: None, art_col: rgb(0x4a4030), art_key: String::new(), lyrics: vec![],
        line: Anim::at(0.0), w_lyrics: Anim::at(0.0),
        vol: 0.5, mute: false, bright: None, net: Default::default(), wx: None, notes: None,
        dark: sys::dark_mode(), awake: false, layout: sys::layout(), battery: sys::battery(), minute: 99,
        bar_col: [0.0; 4], bar_to: [0.0; 4], bar_win: 0, bar_n: 0,
        active: None, active_name: String::new(), names: Default::default(), icons: Default::default(), thumbs: Default::default(),
        dock: Default::default(), spot: Default::default(), menu: vec![], lock: Default::default(), prefs: Default::default(),
        pressed: None, grab: (0, 0), peek: None, hidden: false, timer: 0, paste: None, hotkey: "",
    };
    a.start();
    a.main_loop();
}

impl App {
    fn start(&mut self) {
        unsafe {
            RegisterShellHookWindow(self.hub).ok().ok();
            let _ = windows::Win32::System::DataExchange::AddClipboardFormatListener(self.hub);
            self.hotkey = "—";
            for (m, k, name) in [(MOD_ALT, VK_SPACE, "Alt+Пробел"), (MOD_CONTROL | MOD_ALT, VK_SPACE, "Ctrl+Alt+Пробел")] {
                if RegisterHotKey(Some(self.hub), 1, m | MOD_NOREPEAT, k.0 as u32).is_ok() {
                    self.hotkey = name;
                    break;
                }
            }
            let _ = RegisterHotKey(Some(self.hub), 2, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_L.0 as u32);
        }
        load_wall(sys::wallpaper(), self.sw as usize, self.sh as usize);
        self.make_bar();
        self.dock_apply();
        self.make_widgets();
        if self.conf.hide_taskbar {
            sys::taskbar_hide();
        }
        start_media();
        start_volume();
        if self.conf.w_weather {
            start_weather(self.conf.city.clone(), self.conf.fahrenheit);
        }
        job(|| post(Bg::Net(sys::net())));
        self.refresh_tasks();
        self.beat();
        unsafe {
            SetTimer(Some(self.hub), 4, 300, None);
        }
    }

    pub fn px(&self, v: f32) -> i32 {
        (v * self.g.scale).round() as i32
    }
    pub fn dw(&self) -> f32 {
        self.sw as f32 / self.g.scale
    }
    pub fn dh(&self) -> f32 {
        self.sh as f32 / self.g.scale
    }
    pub fn eco(&self) -> bool {
        self.conf.eco == 1 || (self.conf.eco == 0 && self.weak)
    }
    pub fn accent(&self) -> Rgba {
        rgb([0x0a84ff, 0xbf5af2, 0xff375f, 0xff9f0a, 0x30d158, 0x64d2ff, 0x8e8e93][self.conf.accent as usize % 7])
    }
    pub fn dirty(&mut self, k: K) {
        if let Some(w) = self.wins.get_mut(&k) {
            w.dirty = true;
        }
    }
    pub fn dirty_all(&mut self) {
        self.wins.values_mut().for_each(|w| w.dirty = true);
    }
    pub fn is_open(&self, k: K) -> bool {
        self.wins.get(&k).map(|w| w.closing.is_none()).unwrap_or(false)
    }

    /// The icon of a program; asks the icon thread the first time.
    pub fn icon(&self, key: &str) -> Option<ID2D1Bitmap1> {
        if let Some(i) = self.icons.borrow().get(key) {
            return i.clone();
        }
        self.icons.borrow_mut().insert(key.into(), None);
        bg::icon(key.into(), (self.conf.dock_size.max(48.0) * self.g.scale * 1.5) as i32);
        None
    }
    pub fn name(&self, key: &str) -> String {
        if let Some(n) = self.names.borrow().get(key) {
            return n.clone();
        }
        let n = sys::app_name(key);
        self.names.borrow_mut().insert(key.into(), n.clone());
        n
    }

    /// Creates a window. All sizes in DIP.
    pub fn make(&mut self, k: K, x: f32, y: f32, w: f32, h: f32) {
        let (x, y, pw, ph) = (self.px(x), self.px(y), self.px(w), self.px(h));
        let t = WS_EX_TOOLWINDOW;
        let ex = match k {
            K::Bar => t | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            K::Dock => t | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            K::DockIn => t | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            K::Wid(_) => t | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            K::Prefs => WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            _ => t | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
        };
        // popups refract what is on the screen right now; the rest only the wallpaper
        if matches!(k, K::Cc | K::Spot | K::Menu | K::Notes) {
            // a panel that is still fading out must not be caught in the glass of the new one
            let old: Vec<K> = [K::Cc, K::Spot, K::Menu, K::Notes].into_iter().filter(|o| self.wins.contains_key(o)).collect();
            if !old.is_empty() {
                old.iter().for_each(|o| self.drop_win(*o));
                unsafe {
                    let _ = DwmFlush();
                    let _ = DwmFlush();
                }
            }
        }
        let snap = matches!(k, K::Cc | K::Spot | K::Menu | K::Notes).then(|| sys::grab(x - 40, y - 40, pw + 80, ph + 80).map(Rc::new)).flatten();
        let hwnd = make(CLASS, ex, x, y, pw, ph);
        unsafe {
            if ex.contains(WS_EX_LAYERED) {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), if k == K::DockIn { 1 } else { 255 }, LWA_ALPHA);
            }
            if matches!(k, K::Wid(_)) {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, BOTTOM as isize);
            }
        }
        let s = if k == K::DockIn {
            None
        } else {
            match Surface::new(&self.g, hwnd, pw, ph) {
                Ok(s) => Some(s),
                Err(_) => relaunch(),
            }
        };
        self.wins.insert(k, Win { hwnd, s, x, y, pw, ph, hits: vec![], mouse: (-1e4, -1e4), hot: None, dirty: true, snap, scroll: 0.0, closing: None });
    }

    /// Shows a made window; popups also take the keyboard. (cx, cy) is where it grows from.
    pub fn reveal(&mut self, k: K, cx: f32, cy: f32) {
        self.render(k);
        let eco = self.eco();
        let Some(w) = self.wins.get(&k) else { return };
        unsafe {
            if let Some(s) = &w.s {
                let (from, t) = match k {
                    K::Lock => (1.04, 0.35),
                    K::Bar | K::Dock | K::Wid(_) => (1.0, 0.3),
                    _ => (0.90, 0.20),
                };
                s.animate(&self.g, true, cx, cy, from, if eco { 0.01 } else { t });
            }
            if matches!(k, K::Bar | K::Dock | K::DockIn | K::Wid(_)) {
                let _ = ShowWindow(w.hwnd, SW_SHOWNOACTIVATE);
            } else {
                let _ = ShowWindow(w.hwnd, SW_SHOW);
                raise(w.hwnd, k != K::Prefs);
                let _ = SetFocus(Some(w.hwnd));
            }
        }
    }

    pub fn close(&mut self, k: K) {
        let eco = self.eco();
        let Some(w) = self.wins.get_mut(&k) else { return };
        if w.closing.is_some() {
            return;
        }
        let t = if eco { 0.01 } else if k == K::Lock { 0.28 } else { 0.14 };
        w.closing = Some(Instant::now() + Duration::from_secs_f32(t + 0.02));
        if let Some(s) = &w.s {
            s.animate(&self.g, false, s.w / 2.0, if k == K::Prefs || k == K::Lock { s.h / 2.0 } else { 0.0 }, if k == K::Lock { 1.05 } else { 0.94 }, t);
        }
        if k == K::Prefs {
            self.thumbs.borrow_mut().clear();
            self.prefs.typing = false;
        }
        if k == K::Spot {
            self.spot.close();
        }
    }
    pub fn close_popups(&mut self, but: Option<K>) {
        for k in [K::Cc, K::Spot, K::Menu, K::Notes] {
            if Some(k) != but {
                self.close(k);
            }
        }
    }
    pub fn drop_win(&mut self, k: K) {
        if let Some(w) = self.wins.remove(&k) {
            drop(w.s);
            unsafe {
                let _ = DestroyWindow(w.hwnd);
            }
        }
    }

    fn render(&mut self, k: K) {
        let Some(w) = self.wins.get(&k) else { return };
        let Some(s) = &w.s else { return };
        let g = self.g.clone();
        let back = w.snap.clone().unwrap_or_else(|| self.wall.clone());
        let mut c: Canvas<Act> = Canvas::begin(&g, s, back, self.wall_soft.clone(), (w.x as f32, w.y as f32), w.mouse, self.conf.tint);
        match k {
            K::Bar => self.draw_bar(&mut c),
            K::Dock => self.draw_dock(&mut c),
            K::Cc => self.draw_cc(&mut c),
            K::Menu => self.draw_menu(&mut c),
            K::Notes => self.draw_notes(&mut c),
            K::Spot => self.draw_spot(&mut c),
            K::Lock => self.draw_lock(&mut c),
            K::Prefs => self.draw_prefs(&mut c, w.scroll),
            K::Wid(i) => self.draw_widget(&mut c, i),
            K::DockIn => {}
        }
        match c.end() {
            Ok(h) => {
                if let Some(w) = self.wins.get_mut(&k) {
                    w.hits = h;
                    w.dirty = false;
                }
            }
            // the video driver was restarted or updated
            Err(_) => relaunch(),
        }
    }

    fn main_loop(&mut self) {
        let mut last = Instant::now();
        let mut was = false;
        loop {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        return;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            for e in QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut())) {
                self.event(e);
            }
            let dt = if was { last.elapsed().as_secs_f32().min(0.05) } else { 0.016 };
            last = Instant::now();
            was = self.tick(dt);
            let d: Vec<K> = self.wins.iter().filter(|(_, w)| w.dirty && w.closing.is_none()).map(|(k, _)| *k).collect();
            for k in d {
                self.render(k);
            }
            unsafe {
                if was {
                    // one frame of the monitor; half as often in the light mode
                    for _ in 0..if self.eco() { 2 } else { 1 } {
                        if DwmFlush().is_err() {
                            std::thread::sleep(Duration::from_millis(16));
                        }
                    }
                } else if QUEUE.with(|q| q.borrow().is_empty()) {
                    MsgWaitForMultipleObjectsEx(None, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        }
    }

    /// Moves animations on. True while something still moves.
    fn tick(&mut self, dt: f32) -> bool {
        let eco = self.eco();
        let mut on = false;
        let gone: Vec<K> = self.wins.iter().filter(|(_, w)| w.closing.map(|t| t <= Instant::now()).unwrap_or(false)).map(|(k, _)| *k).collect();
        for k in gone {
            self.drop_win(k);
        }
        on |= self.wins.values().any(|w| w.closing.is_some());
        if self.dock_tick(dt, eco) {
            self.dirty(K::Dock);
            on = true;
        }
        if self.bar_col != self.bar_to {
            let k = if eco { 1.0 } else { 1.0 - (-dt * 11.0).exp() };
            let far = (0..4).map(|i| (self.bar_to[i] - self.bar_col[i]).abs()).fold(0.0, f32::max);
            for i in 0..4 {
                self.bar_col[i] = if far < 0.006 { self.bar_to[i] } else { self.bar_col[i] + (self.bar_to[i] - self.bar_col[i]) * k };
            }
            self.dirty(K::Bar);
            on = true;
        }
        let a = self.line.step(dt, eco);
        let b = self.w_lyrics.step(dt, eco);
        if a || b {
            self.dirty(K::Wid(3));
            self.dirty(K::Lock);
            on = true;
        }
        if self.is_open(K::Lock) && self.lock.tick(dt, eco) {
            self.dirty(K::Lock);
            on = true;
        }
        if let Some(t) = self.save_at {
            if t <= Instant::now() {
                self.save_at = None;
                conf::save(&self.conf);
            }
        }
        if let Some(t) = self.paste {
            if t <= Instant::now() {
                self.paste = None;
                sys::keys(&[VK_CONTROL, VK_V]);
            } else {
                on = true;
            }
        }
        on
    }

    pub fn save(&mut self) {
        self.save_at = Some(Instant::now() + Duration::from_millis(700));
    }
    pub fn paste_soon(&mut self) {
        self.paste = Some(Instant::now() + Duration::from_millis(250));
    }

    /// Lyrics are on the screen somewhere, so their lines have to follow the song.
    fn singing(&self) -> bool {
        self.media.playing && !self.lyrics.is_empty() && !self.hidden && (self.w_lyrics.to > 0.5 && self.conf.w_player || self.is_open(K::Lock) && self.lock.lyr.to > 0.5)
    }
    pub fn set_line(&mut self) {
        let t = self.media.now() + 0.25;
        let i = self.lyrics.iter().rposition(|l| l.0 <= t).unwrap_or(0) as f32;
        if (i - self.line.to).abs() > 3.0 {
            self.line.v = i;
            self.dirty(K::Wid(3));
            self.dirty(K::Lock);
        }
        self.line.to = i;
    }

    /// The only regular work: once a second, or four times while lyrics are shown.
    fn beat(&mut self) {
        let want = if self.singing() { 250 } else { 1000 };
        if want != self.timer {
            self.timer = want;
            unsafe {
                SetTimer(Some(self.hub), 1, want, None);
            }
        }
        if self.singing() {
            self.set_line();
        }
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        if t.wMinute != self.minute {
            self.minute = t.wMinute;
            self.battery = sys::battery();
            for k in [K::Bar, K::Lock, K::Wid(1), K::Wid(2), K::Notes] {
                self.dirty(k);
            }
        }
        // a game or a video on the whole screen: go away completely
        let full = !self.is_open(K::Lock) && sys::fullscreen(self.sw, self.sh);
        if full != self.hidden {
            self.hidden = full;
            for k in [K::Bar, K::Dock, K::DockIn] {
                if let Some(w) = self.wins.get(&k) {
                    unsafe {
                        let _ = ShowWindow(w.hwnd, if full { SW_HIDE } else { SW_SHOWNOACTIVATE });
                    }
                }
            }
        }
        if self.hidden {
            return;
        }
        if let Some(w) = self.wins.get(&K::Bar) {
            sys::yield_to_island(w.hwnd, self.px(panels::BAR), self.sw);
        }
        if self.media.playing {
            for k in [K::Lock, K::Cc] {
                self.dirty(k);
            }
            if !self.active.as_ref().map(|a| unsafe { IsZoomed(sys::hw(a.hwnd)).as_bool() }).unwrap_or(false) {
                self.dirty(K::Wid(3));
            }
        }
        let l = sys::layout();
        if l != self.layout {
            self.layout = l;
            self.dirty(K::Bar);
        }
        if let Some(p) = self.peek {
            if p.elapsed().as_secs() > 12 {
                self.peek = None;
            }
        }
        if self.conf.hide_taskbar && self.peek.is_none() && sys::taskbar_visible() {
            sys::taskbar_hide();
        }
        if self.conf.lock_idle >= 1.0 && !self.awake && !self.is_open(K::Lock) && sys::idle_secs() as f32 >= self.conf.lock_idle.round() * 60.0 {
            self.show_lock();
        }
        if let Some(t) = self.save_at {
            if t <= Instant::now() {
                self.save_at = None;
                conf::save(&self.conf);
            }
        }
    }

    /// Looks which window is maximised and what colour its upper edge has.
    fn bar_look(&mut self) {
        if self.hidden || self.is_open(K::Lock) {
            return;
        }
        let m = if self.conf.bar_adapt { sys::maximised(self.sw) } else { 0 };
        self.bar_n += 1;
        if m != self.bar_win {
            self.bar_win = m;
            self.bar_n = 0;
        }
        if m == 0 {
            // keeps the colour while it fades away
            self.bar_to = [self.bar_col[0], self.bar_col[1], self.bar_col[2], 0.0];
            return;
        }
        // often while the window is still unfolding, then about once a second: the page or the tab may change
        if self.bar_n > 3 && self.bar_n % 4 != 0 {
            return;
        }
        let popup = [K::Cc, K::Spot, K::Menu, K::Notes].iter().any(|k| self.wins.contains_key(k));
        if popup || sys::covered(self.sw, self.sh, m) {
            return;
        }
        if let Some(c) = sys::strip_color(self.px(panels::BAR) + 2, self.sw) {
            if self.bar_col[3] < 0.02 {
                self.bar_col = [c[0], c[1], c[2], self.bar_col[3]];
            }
            self.bar_to = [c[0], c[1], c[2], 1.0];
        }
    }

    pub fn refresh_tasks(&mut self) {
        let f = unsafe { GetForegroundWindow() };
        let t = sys::tasks();
        if let Some(a) = t.iter().find(|x| x.hwnd == f.0 as isize) {
            self.active = Some(a.clone());
        } else if sys::is_desktop(f) {
            self.active = None;
        } else if !t.iter().any(|x| self.active.as_ref().map(|a| a.hwnd == x.hwnd).unwrap_or(false)) {
            // a tool window or one of our panels has the keyboard: the front program is the next one below
            self.active = t.iter().find(|x| unsafe { !IsIconic(sys::hw(x.hwnd)).as_bool() }).cloned();
        }
        let n = self.active.as_ref().map(|a| self.name(&a.key)).unwrap_or_else(|| "Рабочий стол".into());
        if n != self.active_name {
            self.active_name = n;
            self.dirty(K::Bar);
        }
        self.dock_items(t);
    }

    fn find(&self, h: HWND) -> Option<K> {
        self.wins.iter().find(|(_, w)| w.hwnd == h).map(|(k, _)| *k)
    }

    fn event(&mut self, e: Ev) {
        let Ev(h, m, wp, lp) = e;
        if h == self.hub {
            return self.hub_event(m, wp, lp);
        }
        let Some(k) = self.find(h) else { return };
        let s = self.g.scale;
        let xy = ((lp & 0xffff) as i16 as f32 / s, (lp >> 16 & 0xffff) as i16 as f32 / s);
        match m {
            WM_MOUSEMOVE => {
                unsafe {
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                self.moved(k, xy)
            }
            WM_MOUSELEAVE => self.moved(k, (-1e4, -1e4)),
            WM_LBUTTONDOWN => {
                self.moved(k, xy);
                let k = if k == K::DockIn { K::Dock } else { k };
                match k {
                    K::Bar | K::Dock | K::Wid(_) => self.close_popups(None),
                    _ => {}
                }
                if k != K::Prefs || self.prefs.typing {
                    self.prefs.typing = false;
                    self.dirty(K::Prefs);
                }
                match self.hit(k) {
                    Some((q, a)) => {
                        let mut c = POINT::default();
                        unsafe {
                            SetCapture(h);
                            let _ = GetCursorPos(&mut c);
                        }
                        let w = &self.wins[&k];
                        self.grab = (c.x - w.x, c.y - w.y);
                        if matches!(a, Act::LockCard) {
                            self.lock.grab = Some(xy.1);
                        }
                        self.slide(k, q, &a, false);
                        self.pressed = Some((k, q, a));
                    }
                    None if k == K::Spot => self.close(k),
                    None => {}
                }
            }
            WM_LBUTTONUP => {
                if let Some((k, q, a)) = self.pressed.take() {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    if self.slide(k, q, &a, true) {
                        return;
                    }
                    let at = self.wins.get(&k).map(|w| w.mouse).unwrap_or_default();
                    if q.has(at) || matches!(a, Act::LockCard) {
                        self.act(k, q, a);
                    }
                }
            }
            WM_CAPTURECHANGED => {}
            WM_RBUTTONUP => {
                self.moved(k, xy);
                match k {
                    K::DockIn => {
                        if let Some((q, Act::Dock(i))) = self.hit(K::Dock) {
                            self.dock_menu(i, q);
                        }
                    }
                    K::Bar => self.act(K::Bar, r(8.0, 0.0, 30.0, 28.0), Act::LogoMenu),
                    K::Wid(_) => {
                        self.prefs.page = prefs::WIDGETS;
                        self.act(k, R::default(), Act::Open(K::Prefs));
                    }
                    _ => {}
                }
            }
            WM_MOUSEWHEEL => {
                let d = (wp >> 16 & 0xffff) as i16 as f32 / 120.0;
                match k {
                    K::Bar => {
                        self.vol = (self.vol + d * 0.04).clamp(0.0, 1.0);
                        bg::volume(Some(self.vol));
                    }
                    K::Prefs => {
                        let max = self.prefs_max();
                        if let Some(w) = self.wins.get_mut(&k) {
                            w.scroll = (w.scroll - d * 70.0).clamp(0.0, max);
                            w.dirty = true;
                        }
                    }
                    K::Spot => self.spot_move(-d as i32),
                    _ => {}
                }
            }
            WM_ACTIVATE => {
                if wp & 0xffff == 0 && matches!(k, K::Cc | K::Spot | K::Menu | K::Notes) {
                    self.close(k);
                }
            }
            WM_KEYDOWN => {
                let v = VIRTUAL_KEY(wp as u16);
                if k == K::Lock {
                    if matches!(v, VK_RETURN | VK_ESCAPE | VK_SPACE) {
                        self.close(K::Lock);
                    }
                } else if k == K::Spot {
                    self.spot_key(v);
                } else if v == VK_ESCAPE {
                    self.close(k);
                }
            }
            WM_CHAR => {
                let Some(c) = char::from_u32(wp as u32) else { return };
                if k == K::Spot {
                    self.spot_char(c);
                } else if k == K::Prefs && self.prefs.typing {
                    match c {
                        '\u{8}' => drop(self.conf.city.pop()),
                        '\r' => self.prefs.typing = false,
                        c if !c.is_control() && self.conf.city.chars().count() < 40 => self.conf.city.push(c),
                        _ => {}
                    }
                    start_weather(self.conf.city.clone(), self.conf.fahrenheit);
                    self.save();
                    self.dirty(k);
                }
            }
            WM_CLOSE => self.close(k),
            _ => {}
        }
    }

    fn hub_event(&mut self, m: u32, wp: usize, lp: isize) {
        match m {
            WM_TIMER if wp == 1 => self.beat(),
            WM_TIMER if wp == 2 => {
                unsafe {
                    let _ = KillTimer(Some(self.hub), 2);
                }
                self.refresh_tasks();
            }
            WM_TIMER if wp == 4 => self.bar_look(),
            WM_TIMER if wp == 3 => {
                unsafe {
                    let _ = KillTimer(Some(self.hub), 3);
                }
                self.spot.clip_changed(self.hub);
            }
            WM_HOTKEY if wp == 1 => {
                if self.is_open(K::Spot) {
                    self.close(K::Spot)
                } else {
                    self.show_spot(0)
                }
            }
            WM_HOTKEY => self.show_lock(),
            WM_CLIPBOARDUPDATE => {
                // later than everybody else: the clipboard can be open in one program at a time
                if self.conf.clip {
                    unsafe {
                        SetTimer(Some(self.hub), 3, 400, None);
                    }
                }
            }
            WM_DISPLAYCHANGE => {
                let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
                // a game that changes the resolution also sends this; it is over when it differs for good
                if (w, h) != (self.sw, self.sh) {
                    self.quit(true);
                }
            }
            WM_SETTINGCHANGE => load_wall(sys::wallpaper(), self.sw as usize, self.sh as usize),
            x if x == WM_APP + 1 => {
                for b in take() {
                    self.news(b);
                }
            }
            x if x == WM_APP + 2 => match wp {
                1 => self.act(K::Bar, R::default(), Act::Open(K::Cc)),
                2 => self.show_spot(lp as usize),
                3 => self.show_lock(),
                4 => self.act(K::Bar, R::default(), Act::Open(K::Notes)),
                5 => self.quit(false),
                _ => {
                    self.prefs.page = lp as usize;
                    self.act(K::Bar, R::default(), Act::Open(K::Prefs))
                }
            },
            x if x == unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) } => {
                // windows come and go in bursts: look once, a moment later
                unsafe {
                    SetTimer(Some(self.hub), 2, 60, None);
                }
            }
            x if x == unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) } => self.quit(true),
            _ => {}
        }
    }

    fn news(&mut self, b: Bg) {
        match b {
            Bg::Media(m) => {
                if m.key() != self.media.key() {
                    self.lyrics.clear();
                    self.line = Anim::at(0.0);
                }
                self.media = m;
                self.set_line();
                self.beat();
                for k in [K::Bar, K::Cc, K::Lock, K::Wid(3)] {
                    self.dirty(k);
                }
            }
            Bg::Art(k, i) => {
                self.art_key = k;
                self.art = i.as_ref().and_then(|i| self.g.bitmap(i));
                self.art_soft = i.as_ref().and_then(|i| {
                    let mut s = i.cover(160, 90);
                    s.blur(6);
                    let b = self.g.bitmap(&s);
                    self.art_back = Some(Rc::new(Back { scale: 160.0 / self.sw as f32, img: s, ox: 0.0, oy: 0.0 }));
                    // the glass drawn over the previous cover is out of date
                    if let Some(s) = self.wins.get(&K::Lock).and_then(|w| w.s.as_ref()) {
                        s.forget_glass();
                    }
                    b
                });
                let c = i.map(|i| i.average()).unwrap_or([0.29, 0.25, 0.19]);
                // dark enough for white letters
                let k = 0.36 / (c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11).max(0.36);
                self.art_col = [c[0] * k, c[1] * k, c[2] * k, 1.0];
                for k in [K::Bar, K::Cc, K::Lock, K::Wid(3)] {
                    self.dirty(k);
                }
            }
            Bg::Lyrics(k, l) => {
                if k == self.media.key() {
                    self.lyrics = l;
                    self.set_line();
                    self.line.v = self.line.to;
                    self.beat();
                    self.dirty(K::Lock);
                    self.dirty(K::Wid(3));
                }
            }
            Bg::Vol(v, m) => {
                if !matches!(self.pressed, Some((_, _, Act::Volume))) {
                    self.vol = v;
                }
                self.mute = m;
                self.dirty(K::Bar);
                self.dirty(K::Cc);
            }
            Bg::Bright(b) => {
                self.bright = b;
                self.dirty(K::Cc);
            }
            Bg::Weather(w) => {
                self.wx = Some(w);
                self.dirty(K::Wid(0));
            }
            Bg::Net(n) => {
                self.net = n;
                self.dirty(K::Bar);
                self.dirty(K::Cc);
            }
            Bg::Apps(a) => self.spot_apps(a),
            Bg::Files(f) => self.spot_files(f),
            Bg::Icon(k, i) => {
                let b = i.and_then(|i| self.g.bitmap(&i));
                self.icons.borrow_mut().insert(k, b);
                self.dirty(K::Dock);
                self.dirty(K::Spot);
            }
            Bg::Thumb(k, i) => {
                let b = i.and_then(|i| self.g.bitmap(&i));
                self.thumbs.borrow_mut().insert(k, b);
                self.dirty(K::Prefs);
            }
            Bg::Notes(n) => {
                self.notes = n;
                self.dirty(K::Notes);
                self.dirty(K::Lock);
            }
            Bg::Wall { path, soft, half } => {
                self.wall_soft = self.g.bitmap(&soft);
                self.wall_half = self.g.bitmap(&half);
                self.wall_path = path;
                self.wall = Rc::new(Back { scale: half.w as f32 / self.sw as f32, img: half, ox: 0.0, oy: 0.0 });
                self.wins.values().filter_map(|w| w.s.as_ref()).for_each(|s| s.forget_glass());
                self.dirty_all();
            }
        }
    }

    fn hit(&self, k: K) -> Option<(R, Act)> {
        let w = self.wins.get(&k)?;
        w.hits.iter().rev().find(|(q, _)| q.has(w.mouse)).cloned()
    }

    fn moved(&mut self, k: K, xy: (f32, f32)) {
        let (k, xy) = if k == K::DockIn { (K::Dock, self.dock_mouse(xy)) } else { (k, xy) };
        let Some(w) = self.wins.get_mut(&k) else { return };
        if w.mouse == xy {
            return;
        }
        w.mouse = xy;
        let hot = w.hits.iter().rev().find(|(q, _)| q.has(xy)).map(|h| h.0);
        if hot != w.hot || k == K::Dock {
            w.hot = hot;
            w.dirty = true;
        }
        if let Some((pk, q, a)) = self.pressed.clone() {
            if pk == k {
                self.slide(k, q, &a, false);
            }
        }
    }

    /// Things that follow the mouse while the button is held. True when the press was only that.
    fn slide(&mut self, k: K, q: R, a: &Act, done: bool) -> bool {
        let Some(w) = self.wins.get(&k) else { return false };
        let v = ((w.mouse.0 - q.x) / q.w.max(1.0)).clamp(0.0, 1.0);
        if w.mouse.0 < -9e3 {
            return matches!(a, Act::Volume | Act::Bright | Act::Seek | Act::Num(..) | Act::Drag | Act::PrefDrag);
        }
        match a {
            Act::Volume => {
                self.vol = v;
                bg::volume(Some(v));
            }
            Act::Bright => {
                self.bright = Some(v);
                bg::bright(v);
            }
            Act::Seek => {
                if self.media.dur > 0.0 && self.media.seek {
                    self.media.pos = v as f64 * self.media.dur;
                    self.media.at = now_ms();
                    self.set_line();
                    if done {
                        media(Cmd::Seek(self.media.pos));
                    }
                }
            }
            Act::Num(f, lo, hi) => {
                *f(&mut self.conf) = lo + (hi - lo) * v;
                self.save();
                self.applied(done);
            }
            Act::Drag | Act::PrefDrag => {
                let mut c = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut c);
                }
                let (g, s) = (self.grab, self.g.scale);
                let top = self.px(28.0);
                if let Some(w) = self.wins.get_mut(&k) {
                    let (x, y) = (c.x - g.0, (c.y - g.1).max(top));
                    if (x, y) != (w.x, w.y) {
                        (w.x, w.y) = (x, y);
                        unsafe {
                            let _ = SetWindowPos(w.hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                        }
                        w.dirty = true;
                    }
                    if let (K::Wid(i), true) = (k, done) {
                        self.conf.wpos[i] = Some((w.x as f32 / s, w.y as f32 / s));
                        self.save();
                    }
                }
                return true;
            }
            Act::LockCard => {
                let y = w.mouse.1;
                self.lock_drag(y, done);
                return false;
            }
            _ => return false,
        }
        self.dirty(k);
        true
    }

    /// Settings changed: rebuild what depends on them.
    pub fn applied(&mut self, done: bool) {
        self.dirty_all();
        if done {
            self.dock_apply();
            self.make_widgets();
        }
    }

    pub fn act(&mut self, k: K, q: R, a: Act) {
        if k == K::Menu {
            self.close(K::Menu);
        }
        let now = |f: fn()| job(f);
        match a {
            Act::Nothing | Act::Seek | Act::Volume | Act::Bright | Act::Num(..) | Act::Drag | Act::PrefDrag => {}
            Act::Open(p) => {
                let open = self.is_open(p);
                self.close_popups(None);
                if open && p != K::Prefs {
                    return;
                }
                match p {
                    K::Cc => self.show_cc(),
                    K::Notes => self.show_notes(),
                    K::Spot => self.show_spot(0),
                    K::Prefs => self.show_prefs(),
                    _ => {}
                }
            }
            Act::LogoMenu | Act::AppMenu | Act::WinMenu | Act::PowerMenu => self.bar_menu(k, q, &a),
            Act::Item(i) => {
                if let Some(a) = self.menu.get(i).and_then(|m| m.act.clone()) {
                    self.act(k, q, a);
                }
            }
            Act::Peek => {
                if self.peek.take().is_some() {
                    sys::taskbar_hide();
                } else {
                    self.peek = Some(Instant::now());
                    sys::taskbar_peek();
                }
            }
            Act::Layout => unsafe {
                let _ = PostMessageW(Some(GetForegroundWindow()), WM_INPUTLANGCHANGEREQUEST, WPARAM(2), LPARAM(1));
                SetTimer(Some(self.hub), 1, 150, None);
                self.timer = 0;
            },
            Act::Url(u) => {
                self.close_popups(None);
                sys::open(u)
            }
            Act::Toggle => {
                self.media.pos = self.media.now();
                self.media.at = now_ms();
                self.media.playing = !self.media.playing;
                media(Cmd::Toggle);
                for k in [K::Bar, K::Cc, K::Lock, K::Wid(3)] {
                    self.dirty(k);
                }
            }
            Act::Next => media(Cmd::Next),
            Act::Prev => media(Cmd::Prev),
            Act::Mute => bg::volume(None),
            Act::Lyrics => {
                if k == K::Lock {
                    self.lock.lyr.to = 1.0 - self.lock.lyr.to;
                    if self.lock.lyr.to > 0.5 {
                        self.lock.big.to = 1.0;
                    }
                } else {
                    self.w_lyrics.to = 1.0 - self.w_lyrics.to;
                }
                self.set_line();
                self.beat();
            }
            Act::Wifi | Act::Bt => {
                let bt = matches!(a, Act::Bt);
                let on = if bt { &mut self.net.bt_on } else { &mut self.net.wifi_on };
                match on {
                    Some(v) => {
                        *v = !*v;
                        let v = *v;
                        job(move || {
                            sys::radio(bt, v);
                            std::thread::sleep(Duration::from_secs(2));
                            post(Bg::Net(sys::net()));
                        });
                        self.dirty(K::Cc);
                    }
                    None => sys::open(if bt { "ms-settings:bluetooth" } else { "ms-settings:network" }),
                }
            }
            Act::Dark => {
                self.dark = !self.dark;
                let d = self.dark;
                job(move || sys::set_dark(d));
                self.dirty(K::Cc);
            }
            Act::Awake => {
                self.awake = !self.awake;
                sys::keep_awake(self.awake);
                self.dirty(K::Cc);
            }
            Act::Eco => {
                self.conf.eco = if self.eco() { 2 } else { 1 };
                self.save();
                self.applied(true);
            }
            Act::Shot => {
                self.close_popups(None);
                sys::open("ms-screenclip:");
            }
            Act::LockShow => self.show_lock(),
            Act::LockWindows => unsafe {
                self.close(K::Lock);
                let _ = windows::Win32::System::Shutdown::LockWorkStation();
            },
            Act::Sleep => now(|| unsafe {
                let _ = windows::Win32::System::Power::SetSuspendState(false, false, false);
            }),
            Act::Restart => sys::open_args("shutdown.exe", "/r /t 0"),
            Act::Shutdown => sys::open_args("shutdown.exe", "/s /hybrid /t 0"),
            Act::Quit => self.quit(false),
            Act::ShellRestart => self.quit(true),
            Act::Dock(i) => self.dock_click(i),
            Act::Win(h) => sys::activate(h),
            Act::WinShow(h, c) => sys::show(h, SHOW_WINDOW_CMD(c)),
            Act::WinTile(h, t) => sys::tile(h, t[0], t[1], t[2], t[3]),
            Act::CloseWin(h) => sys::close(h),
            Act::CloseAll(key) => sys::tasks().iter().filter(|t| t.key == key).for_each(|t| sys::close(t.hwnd)),
            Act::HideOthers(h) => sys::tasks().iter().filter(|t| t.hwnd != h).for_each(|t| sys::show(t.hwnd, SW_MINIMIZE)),
            Act::Run(s) => {
                job(move || sys::open(&s));
            }
            Act::Pin(s) => {
                let p = self.conf.pins.get_or_insert_default();
                if !p.contains(&s) {
                    p.push(s);
                }
                self.save();
                self.refresh_tasks();
            }
            Act::Unpin(s) => {
                self.conf.pins.get_or_insert_default().retain(|p| *p != s);
                self.save();
                self.refresh_tasks();
            }
            Act::Reveal(s) => sys::open_args("explorer.exe", &format!("/select,\"{s}\"")),
            Act::TrashEmpty => now(|| unsafe {
                // Windows asks for confirmation itself
                let _ = SHEmptyRecycleBinW(None, None, 0);
            }),
            Act::Tab(i) => self.spot_tab(i),
            Act::Row(i) => self.spot_run(i),
            Act::Page(i) => {
                self.prefs.page = i;
                if let Some(w) = self.wins.get_mut(&K::Prefs) {
                    w.scroll = 0.0;
                }
                self.dirty(K::Prefs);
            }
            Act::Flag(f) => {
                let v = f(&mut self.conf);
                *v = !*v;
                self.save();
                self.after_flag();
            }
            Act::Pick(f, v) => {
                *f(&mut self.conf) = v;
                self.save();
                self.after_flag();
            }
            Act::Wall(p) => {
                job(move || sys::set_wallpaper(&p));
            }
            Act::City => {
                self.prefs.typing = true;
                self.dirty(K::Prefs);
            }
            Act::Autostart => {
                sys::set_autostart(!sys::autostart());
                self.dirty(K::Prefs);
            }
            Act::Allow => {
                notes_allow();
                sys::open("ms-settings:privacy-notifications");
            }
            Act::CloseMe => self.close(k),
            Act::Cover => {
                self.lock.big.to = 1.0 - self.lock.big.to;
                if self.lock.big.to < 0.5 {
                    self.lock.lyr.to = 0.0;
                }
            }
            Act::LockCard => {}
            Act::Unlock => self.close(K::Lock),
        }
    }

    fn after_flag(&mut self) {
        if self.conf.hide_taskbar {
            sys::taskbar_hide();
        } else {
            sys::taskbar_restore();
        }
        if self.conf.w_weather {
            start_weather(self.conf.city.clone(), self.conf.fahrenheit);
        }
        if !self.conf.clip {
            self.spot.clips.clear();
        }
        self.refresh_tasks();
        self.applied(true);
    }

    /// Puts Windows back as it was and leaves.
    pub fn quit(&mut self, again: bool) {
        conf::save(&self.conf);
        for k in [K::Bar, K::DockIn] {
            if let Some(w) = self.wins.get(&k) {
                sys::unreserve(w.hwnd);
            }
        }
        sys::taskbar_restore();
        if again {
            relaunch();
        }
        std::process::exit(0);
    }

    pub fn hotkey_name(&self) -> &'static str {
        self.hotkey
    }
    pub fn time(&self) -> SYSTEMTIME {
        unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }
    }
    pub fn clock(&self) -> String {
        let t = self.time();
        if self.conf.h24 { format!("{}:{:02}", t.wHour, t.wMinute) } else { format!("{}:{:02}", (t.wHour + 11) % 12 + 1, t.wMinute) }
    }
}

pub const DAYS: [&str; 7] = ["воскресенье", "понедельник", "вторник", "среда", "четверг", "пятница", "суббота"];
pub const DAYS2: [&str; 7] = ["вс", "пн", "вт", "ср", "чт", "пт", "сб"];
pub const MONTHS: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
pub const MONTHS1: [&str; 12] = ["Январь", "Февраль", "Март", "Апрель", "Май", "Июнь", "Июль", "Август", "Сентябрь", "Октябрь", "Ноябрь", "Декабрь"];
pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
pub fn mmss(s: f64) -> String {
    let s = s.max(0.0) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}
