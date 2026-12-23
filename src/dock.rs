//! The dock: pinned and open programs, magnification, bouncing on launch.
use crate::gfx::*;
use crate::*;

#[derive(Clone, PartialEq)]
pub enum It {
    App(String),
    Launch,
    Prefs,
    Trash,
    Line,
}
#[derive(Clone)]
pub struct Item {
    pub it: It,
    pub wins: Vec<sys::Task>,
}
#[derive(Default)]
pub struct Dock {
    pub items: Vec<Item>,
    zoom: f32,
    hide: f32,
    bounce: HashMap<String, Instant>,
    /// size of the window that takes the mouse, DIP
    input: R,
    registered: i32,
}

const PAD: f32 = 7.0;
const GAP: f32 = 5.0;
const LOW: f32 = 6.0;

impl App {
    /// Creates or removes the dock as the settings say, and fits it to them.
    pub fn dock_apply(&mut self) {
        match (self.conf.dock, self.wins.contains_key(&K::DockIn)) {
            (true, false) => self.make_dock(),
            (true, true) => self.dock_place(),
            (false, true) => {
                sys::unreserve(self.wins[&K::DockIn].hwnd);
                self.drop_win(K::Dock);
                self.drop_win(K::DockIn);
                self.dock = Dock { items: std::mem::take(&mut self.dock.items), ..Default::default() };
            }
            _ => {}
        }
    }
    fn make_dock(&mut self) {
        let (w, h) = (self.dw(), 230.0);
        self.make(K::Dock, 0.0, self.dh() - h, w, h);
        self.make(K::DockIn, 0.0, self.dh() - 4.0, w, 4.0);
        self.dock.hide = if self.conf.dock_autohide { 1.0 } else { 0.0 };
        self.dock_place();
        self.reveal(K::Dock, 0.0, 0.0);
        unsafe {
            let _ = ShowWindow(self.wins[&K::DockIn].hwnd, SW_SHOWNOACTIVATE);
        }
    }

    pub fn dock_items(&mut self, t: Vec<sys::Task>) {
        let mut v: Vec<Item> = vec![Item { it: It::App(explorer()), wins: vec![] }, Item { it: It::Launch, wins: vec![] }];
        for p in self.conf.pins.iter().flatten() {
            v.push(Item { it: It::App(p.clone()), wins: vec![] });
        }
        v.push(Item { it: It::Prefs, wins: vec![] });
        let fixed = v.len();
        for t in t {
            match v.iter_mut().find(|i| matches!(&i.it, It::App(k) if same_app(k, &t.key))) {
                Some(i) => i.wins.push(t),
                None if self.conf.dock_running => {
                    if v.len() == fixed {
                        v.push(Item { it: It::Line, wins: vec![] });
                    }
                    v.push(Item { it: It::App(t.key.clone()), wins: vec![t] })
                }
                None => {}
            }
        }
        v.push(Item { it: It::Line, wins: vec![] });
        v.push(Item { it: It::Trash, wins: vec![] });
        let same = v.len() == self.dock.items.len() && v.iter().zip(&self.dock.items).all(|(a, b)| a.it == b.it && a.wins.len() == b.wins.len());
        self.dock.items = v;
        if !same {
            self.dock_place();
            self.dirty(K::Dock);
        }
    }

    /// Icon size: smaller when the icons would not fit the screen.
    fn dock_unit(&self) -> f32 {
        let lines = self.dock.items.iter().filter(|i| i.it == It::Line).count() as f32;
        let n = self.dock.items.len() as f32 - lines;
        ((self.dw() - 60.0 - lines * 13.0) / n.max(1.0) - GAP).min(self.conf.dock_size)
    }

    /// (panel, place of every icon) in the coordinates of the dock window.
    fn dock_layout(&self, mx: f32) -> (R, Vec<R>) {
        let s = self.dock_unit();
        let z = self.dock.zoom * (self.conf.dock_mag - 1.0);
        let wd = |i: &Item| if i.it == It::Line { 13.0 - GAP } else { s };
        let total: f32 = self.dock.items.iter().map(|i| wd(i) + GAP).sum::<f32>() - GAP;
        let base = (self.dw() - total) / 2.0;
        let (mut x, mut sizes) = (base, vec![]);
        for i in &self.dock.items {
            let w0 = wd(i);
            let d = ((x + w0 / 2.0 - mx) / (s * 2.6)).abs().min(1.0);
            let k = if i.it == It::Line { 0.0 } else { (d * std::f32::consts::FRAC_PI_2).cos().powi(2) * z };
            sizes.push(w0 * (1.0 + k));
            x += w0 + GAP;
        }
        let big: f32 = sizes.iter().map(|v| v + GAP).sum::<f32>() - GAP;
        // grow around the mouse, so the icon under it stays there
        let f = ((mx - base) / total).clamp(0.0, 1.0);
        let left = base - (big - total) * if self.dock.zoom > 0.0 { f } else { 0.5 };
        let bottom = 230.0 - LOW - PAD - 3.0 + self.dock.hide * (s + 40.0);
        let mut x = left;
        let mut v = vec![];
        for w0 in sizes {
            v.push(r(x, bottom - w0.max(s), w0, w0.max(s)));
            x += w0 + GAP;
        }
        (r(left - PAD - 3.0, bottom - s - PAD, big + 2.0 * PAD + 6.0, s + 2.0 * PAD + 3.0), v)
    }

    /// Fits the mouse window to the dock and reserves the strip of the screen.
    pub fn dock_place(&mut self) {
        let (p, _) = self.dock_layout(-1e4);
        let auto = self.conf.dock_autohide;
        let s = self.dock_unit();
        let q = if auto && self.dock.hide > 0.5 {
            r(p.x, self.dh() - 3.0, p.w, 3.0)
        } else {
            let up = if self.dock.zoom > 0.0 { s * (self.conf.dock_mag - 1.0) + 6.0 } else { 0.0 };
            let side = if self.dock.zoom > 0.0 { s * 1.2 } else { 0.0 };
            let h = s + 2.0 * PAD + 3.0 + LOW + up;
            r(p.x - side, self.dh() - h, p.w + 2.0 * side, h)
        };
        let want = if auto { 0 } else { self.px(s + 2.0 * PAD + 3.0 + LOW + 4.0) };
        let (sw, sh) = (self.sw, self.sh);
        let (x, y, w, h) = (self.px(q.x), self.px(q.y), self.px(q.w), self.px(q.h));
        let Some(i) = self.wins.get_mut(&K::DockIn) else { return };
        if q != self.dock.input {
            self.dock.input = q;
            (i.x, i.y, i.pw, i.ph) = (x, y, w, h);
            unsafe {
                let _ = SetWindowPos(i.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        if want != self.dock.registered {
            if want == 0 {
                sys::unreserve(i.hwnd);
            } else {
                sys::reserve(i.hwnd, false, want, sw, sh, self.dock.registered == 0);
            }
            self.dock.registered = want;
        }
    }

    /// From the mouse window to the dock window.
    pub fn dock_mouse(&self, p: (f32, f32)) -> (f32, f32) {
        if p.0 < -9e3 {
            return p;
        }
        let q = self.dock.input;
        (p.0 + q.x, p.1 + q.y - (self.dh() - 230.0))
    }

    pub fn dock_tick(&mut self, dt: f32, eco: bool) -> bool {
        let Some(w) = self.wins.get(&K::Dock) else { return false };
        let over = w.mouse.0 > -9e3;
        let menu = self.is_open(K::Menu);
        let zoom = if over && self.conf.dock_zoom && !eco && !menu { 1.0 } else { 0.0 };
        let hide = if self.conf.dock_autohide && !over && !menu { 1.0 } else { 0.0 };
        let mut on = false;
        for (v, to, sp) in [(&mut self.dock.zoom, zoom, 16.0), (&mut self.dock.hide, hide, 12.0)] {
            if *v != to {
                *v += (to - *v) * (1.0 - (-dt * sp).exp());
                if (*v - to).abs() < 0.01 || eco {
                    *v = to;
                }
                on = true;
            }
        }
        if on {
            self.dock_place();
        }
        let n = self.dock.bounce.len();
        self.dock.bounce.retain(|_, t| t.elapsed().as_secs_f32() < 1.4);
        on || n > 0
    }

    pub fn draw_dock(&self, c: &mut Canvas<Act>) {
        if self.dock.hide > 0.99 {
            return;
        }
        let mx = c.mouse.0;
        let (p, v) = self.dock_layout(mx);
        c.dark(p, 20.0);
        let mut tip = None;
        for (i, (it, q)) in self.dock.items.iter().zip(&v).enumerate() {
            let mut q = *q;
            let area = r(q.x - GAP / 2.0, q.y, q.w + GAP, p.y + p.h - q.y + LOW);
            let on = c.over(area);
            match &it.it {
                It::Line => {
                    c.fill(r(q.cx() - 0.5, p.y + 10.0, 1.0, p.h - 20.0), 0.0, w(0.28));
                    continue;
                }
                It::App(k) => {
                    if let Some(t) = self.dock.bounce.get(k) {
                        q.y -= (t.elapsed().as_secs_f32() * 9.0 / 2.0).sin().abs() * 16.0;
                    }
                    match self.icon(k) {
                        Some(b) => c.image(&b, q.inset(q.w * 0.04), 1.0),
                        None => c.fill(q.inset(4.0), 10.0, w(0.12)),
                    }
                    if !it.wins.is_empty() {
                        c.dot(q.cx(), p.y + p.h - 4.0, 2.0, w(0.9));
                    }
                }
                It::Launch => {
                    let t = tile(c, q, rgb(0xe9ebf0));
                    let k = t.w / 5.2;
                    for n in 0..9 {
                        let col = [0xff453a, 0xff9f0a, 0xffd60a, 0x30d158, 0x64d2ff, 0x0a84ff, 0xbf5af2, 0xff375f, 0x8e8e93][n];
                        c.fill(r(t.cx() + (n % 3) as f32 * k * 1.3 - k * 1.8, t.cy() + (n / 3) as f32 * k * 1.3 - k * 1.8, k, k), k * 0.3, rgb(col));
                    }
                }
                It::Prefs => {
                    let t = tile(c, q, rgb(0x6d7078));
                    c.icon('\u{E713}', t.cx(), t.cy(), t.w * 0.62, WHITE);
                }
                It::Trash => {
                    let t = tile(c, q, rgb(0xdfe3e8));
                    c.icon('\u{E74D}', t.cx(), t.cy(), t.w * 0.52, rgb(0x5a6068));
                }
            }
            c.hit(area, Act::Dock(i));
            if on {
                tip = Some((q, self.dock_name(it)));
            }
        }
        if let (Some((q, s)), false) = (tip, self.is_open(K::Menu)) {
            let wd = c.g.measure(&s, Font::Ui, 13.0, 500).min(300.0) + 24.0;
            let t = r((q.cx() - wd / 2.0).clamp(4.0, c.w - wd - 4.0), q.y - 38.0, wd, 27.0);
            c.fill(t, 9.0, [0.11, 0.12, 0.15, 0.94]);
            c.stroke(t.inset(0.5), 9.0, w(0.18), 1.0);
            c.text(&s, r(t.x, t.y, t.w, 26.0), 13.0, 500, WHITE, Al::C);
        }
    }

    fn dock_name(&self, i: &Item) -> String {
        match &i.it {
            It::App(k) => self.name(k),
            It::Launch => "Программы".into(),
            It::Prefs => "Настройки".into(),
            It::Trash => "Корзина".into(),
            It::Line => String::new(),
        }
    }

    pub fn dock_click(&mut self, i: usize) {
        let Some(it) = self.dock.items.get(i).cloned() else { return };
        match it.it {
            It::App(k) => {
                if it.wins.is_empty() {
                    if !self.eco() {
                        self.dock.bounce.insert(k.clone(), Instant::now());
                    }
                    job(move || sys::open(&k));
                    return;
                }
                let f = self.active.as_ref().map(|a| a.hwnd).unwrap_or(0);
                let min = |h: isize| unsafe { IsIconic(sys::hw(h)).as_bool() };
                match it.wins.iter().position(|t| t.hwnd == f && !min(f)) {
                    // the front window again: fold it, or go to the program's next one
                    Some(_) if it.wins.len() == 1 => sys::show(f, SW_MINIMIZE),
                    Some(p) => sys::activate(it.wins[(p + 1) % it.wins.len()].hwnd),
                    None => sys::activate(it.wins[0].hwnd),
                }
            }
            It::Launch => self.show_spot(0),
            It::Prefs => self.act(K::Dock, R::default(), Act::Open(K::Prefs)),
            It::Trash => sys::open("shell:RecycleBinFolder"),
            It::Line => {}
        }
    }

    pub fn dock_menu(&mut self, i: usize, q: R) {
        let Some(it) = self.dock.items.get(i).cloned() else { return };
        let mut m = vec![];
        match it.it {
            It::App(k) => {
                for t in it.wins.iter().take(10) {
                    let s: String = t.title.chars().take(48).collect();
                    m.push(mi(&s, '\u{E737}', Act::Win(t.hwnd)));
                }
                if !it.wins.is_empty() {
                    m.push(sep());
                }
                m.push(mi(if it.wins.is_empty() { "Открыть" } else { "Новое окно" }, '\u{E8A7}', Act::Run(k.clone())));
                if !k.eq_ignore_ascii_case(&explorer()) {
                    if self.conf.pins.iter().flatten().any(|p| p.eq_ignore_ascii_case(&k)) {
                        m.push(mi("Убрать из Dock", '\u{E77A}', Act::Unpin(k.clone())));
                    } else {
                        m.push(mi("Оставить в Dock", '\u{E718}', Act::Pin(k.clone())));
                    }
                }
                if !k.starts_with("shell:") {
                    m.push(mi("Показать в проводнике", '\u{E838}', Act::Reveal(k.clone())));
                }
                if !it.wins.is_empty() {
                    m.push(sep());
                    m.push(mi("Завершить", '\u{E711}', Act::CloseAll(k)));
                }
            }
            It::Trash => {
                m.push(mi("Открыть", '\u{E838}', Act::Url("shell:RecycleBinFolder")));
                m.push(mi("Очистить корзину…", '\u{E74D}', Act::TrashEmpty));
            }
            _ => m.push(mi("Настройки Dock…", '\u{E713}', Act::Page(prefs::DOCK))),
        }
        let y = self.dh() - self.dock_unit() - 2.0 * PAD - LOW;
        self.show_menu(m, q.cx() - 60.0, y + 4.0, true);
    }
}

fn explorer() -> String {
    format!("{}\\explorer.exe", std::env::var("WINDIR").unwrap_or("C:\\Windows".into()))
}

/// The same program, or a helper of it from the same folder (Steam draws its windows from steamwebhelper.exe).
fn same_app(pin: &str, key: &str) -> bool {
    if pin.eq_ignore_ascii_case(key) {
        return true;
    }
    let (p, k) = (pin.to_lowercase(), key.to_lowercase());
    let Some((dir, _)) = p.rsplit_once('\\') else { return false };
    let windows = std::env::var("WINDIR").unwrap_or_default().to_lowercase();
    !dir.starts_with(&windows) && dir.matches('\\').count() > 1 && k.strip_prefix(dir).is_some_and(|r| r.starts_with('\\') && r.contains("helper"))
}

/// A rounded square like the icons of macOS.
fn tile(c: &Canvas<Act>, q: R, col: Rgba) -> R {
    let t = q.inset(q.w * 0.08);
    c.fill(t, t.w * 0.235, col);
    c.fill(r(t.x, t.y, t.w, t.h * 0.5), t.w * 0.235, w(0.10));
    c.stroke(t.inset(0.5), t.w * 0.235, w(0.35), 1.0);
    t
}
