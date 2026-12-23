//! The Settings window.
use crate::gfx::*;
use crate::*;

#[derive(Default)]
pub struct Prefs {
    pub page: usize,
    pub typing: bool,
    walls: Vec<String>,
}
pub const DOCK: usize = 2;
pub const CC: usize = 4;
pub const WIDGETS: usize = 5;
pub const WALLS: usize = 7;
pub const ABOUT: usize = 8;
const PAGES: [(&str, char, u32); 9] = [
    ("Основные", '\u{E713}', 0x8e8e93),
    ("Оформление", '\u{E771}', 0x1c1c1e),
    ("Dock", '\u{E90E}', 0x3a3a3c),
    ("Строка меню", '\u{E8FD}', 0x0a84ff),
    ("Пункт управления", '\u{E9E9}', 0x8e8e93),
    ("Виджеты", '\u{E80A}', 0xff9f0a),
    ("Экран блокировки", '\u{E72E}', 0x3a3a3c),
    ("Обои", '\u{E91B}', 0x64d2ff),
    ("О программе", '\u{E946}', 0x8e8e93),
];
const W: f32 = 860.0;
const H: f32 = 600.0;
const SIDE: f32 = 216.0;

type C<'a> = Canvas<'a, Act>;

/// Lays rows of a page out one below another.
struct Rows<'b, 'a> {
    c: &'b mut C<'a>,
    x: f32,
    y: f32,
    w: f32,
    accent: Rgba,
}
impl Rows<'_, '_> {
    fn head(&mut self, t: &str) {
        self.c.text(t, r(self.x + 4.0, self.y + 6.0, self.w, 20.0), 12.0, 600, w(0.6), Al::L);
        self.y += 30.0;
    }
    fn row(&mut self, t: &str, s: &str) -> R {
        let h = if s.is_empty() { 42.0 } else { 54.0 };
        let q = r(self.x, self.y, self.w, h);
        self.c.fill(q, 11.0, w(0.07));
        let tw = self.w - 250.0;
        if s.is_empty() {
            self.c.text(t, r(q.x + 14.0, q.y, tw, h - 1.0), 13.0, 500, WHITE, Al::L);
        } else {
            self.c.text(t, r(q.x + 14.0, q.y + 8.0, tw + 150.0, 19.0), 13.0, 500, WHITE, Al::L);
            self.c.text(s, r(q.x + 14.0, q.y + 27.0, tw + 150.0, 17.0), 11.0, 400, w(0.58), Al::L);
        }
        self.y += h + 6.0;
        q
    }
    fn flag(&mut self, t: &str, s: &str, on: bool, f: Flag) {
        let q = self.row(t, s);
        self.c.switch(q.x + q.w - 50.0, q.cy(), on, self.accent, Act::Flag(f));
    }
    fn num(&mut self, t: &str, v: f32, lo: f32, hi: f32, show: String, f: Num) {
        let q = self.row(t, "");
        let b = r(q.x + q.w - 214.0, q.cy() - 11.0, 150.0, 22.0);
        self.c.slider(b, (v - lo) / (hi - lo), self.accent, true, Act::Num(f, lo, hi));
        self.c.text(&show, r(b.x + b.w + 8.0, b.y, 46.0, 22.0), 12.0, 500, w(0.75), Al::R);
    }
    fn pick(&mut self, t: &str, s: &str, v: u32, l: &[&str], f: Pick) {
        let q = self.row(t, s);
        let ws: Vec<f32> = l.iter().map(|t| self.c.g.measure(t, Font::Ui, 12.0, 500) + 22.0).collect();
        let total: f32 = ws.iter().sum();
        let mut x = q.x + q.w - 12.0 - total;
        self.c.fill(r(x - 2.0, q.cy() - 13.0, total + 4.0, 26.0), 8.0, w(0.10));
        for (i, t) in l.iter().enumerate() {
            let b = r(x, q.cy() - 11.0, ws[i], 22.0);
            if v == i as u32 {
                self.c.fill(b, 6.5, w(0.28));
            }
            self.c.text(t, r(b.x, b.y, b.w, 21.0), 12.0, 500, WHITE, Al::C);
            self.c.hit(b, Act::Pick(f, i as u32));
            x += ws[i];
        }
    }
    fn colors(&mut self, t: &str, v: u32, l: &[u32], f: Pick) {
        let q = self.row(t, "");
        for (i, k) in l.iter().enumerate() {
            let x = q.x + q.w - 22.0 - (l.len() - 1 - i) as f32 * 27.0;
            self.c.dot(x, q.cy(), 8.5, rgb(*k));
            if v == i as u32 {
                self.c.stroke(r(x - 11.5, q.cy() - 11.5, 23.0, 23.0), 11.5, WHITE, 1.6);
            }
            self.c.hit(r(x - 13.0, q.cy() - 13.0, 26.0, 26.0), Act::Pick(f, i as u32));
        }
    }
    fn button(&mut self, t: &str, s: &str, b: &str, a: Act) {
        let q = self.row(t, s);
        let bw = self.c.g.measure(b, Font::Ui, 12.0, 500) + 26.0;
        let b2 = r(q.x + q.w - bw - 12.0, q.cy() - 12.5, bw, 25.0);
        self.c.fill(b2, 8.0, w(if self.c.over(b2) { 0.28 } else { 0.17 }));
        self.c.text(b, r(b2.x, b2.y, bw, 24.0), 12.0, 500, WHITE, Al::C);
        self.c.hit(b2, a);
    }
}

impl App {
    pub fn show_prefs(&mut self) {
        if self.prefs.page >= PAGES.len() {
            self.prefs.page = 0;
        }
        self.prefs.walls = walls(&self.wall_path, &self.conf.wall_dir);
        if self.is_open(K::Prefs) {
            raise(self.wins[&K::Prefs].hwnd, false);
            self.dirty(K::Prefs);
            return;
        }
        self.drop_win(K::Prefs);
        let (x, y) = ((self.dw() - W) / 2.0, ((self.dh() - H) / 2.0 - 10.0).max(30.0));
        self.make(K::Prefs, x, y, W, H);
        self.reveal(K::Prefs, W / 2.0, H / 2.0);
    }
    /// How far the page can be scrolled.
    pub fn prefs_max(&self) -> f32 {
        let h = match self.prefs.page {
            1 => 420.0,
            6 => 800.0,
            WALLS => 80.0 + (self.prefs.walls.len() as f32 / 3.0).ceil() * 134.0,
            _ => 560.0,
        };
        (h - (H - 60.0)).max(0.0)
    }

    pub fn draw_prefs(&self, c: &mut C, scroll: f32) {
        let all = r(0.0, 0.0, W, H);
        c.frost(all, 16.0, [0.09, 0.10, 0.13, 0.62]);
        c.fill(r(8.0, 8.0, SIDE - 8.0, H - 16.0), 11.0, w(0.06));
        c.hit(r(0.0, 0.0, W, 52.0), Act::PrefDrag);
        for (i, k) in [0xff5f57, 0xfebc2e, 0x28c840].iter().enumerate() {
            c.dot(27.0 + i as f32 * 20.0, 28.0, 6.0, rgb(*k));
        }
        c.hit(r(17.0, 18.0, 20.0, 20.0), Act::CloseMe);
        if c.over(r(17.0, 18.0, 60.0, 20.0)) {
            c.icon('\u{E711}', 27.0, 28.0, 7.0, [0.0, 0.0, 0.0, 0.7]);
        }
        let user = std::env::var("USERNAME").unwrap_or_default();
        c.dot(37.0, 73.0, 16.0, w(0.22));
        c.text(&user.chars().next().unwrap_or('•').to_uppercase().to_string(), r(21.0, 56.0, 32.0, 32.0), 15.0, 600, WHITE, Al::C);
        c.text(&user, r(62.0, 56.0, 140.0, 18.0), 13.0, 600, WHITE, Al::L);
        c.text("Локальный пользователь", r(62.0, 73.0, 146.0, 16.0), 10.5, 400, w(0.55), Al::L);
        for (i, p) in PAGES.iter().enumerate() {
            let q = r(15.0, 104.0 + i as f32 * 33.0, SIDE - 22.0, 31.0);
            if i == self.prefs.page {
                c.fill(q, 8.0, self.accent());
            } else if c.over(q) {
                c.fill(q, 8.0, w(0.08));
            }
            c.fill(r(q.x + 8.0, q.y + 5.5, 20.0, 20.0), 5.5, rgb(p.2));
            c.icon(p.1, q.x + 18.0, q.y + 15.5, 11.5, WHITE);
            c.text(p.0, r(q.x + 37.0, q.y, q.w - 40.0, 30.0), 13.0, 500, WHITE, Al::L);
            c.hit(q, Act::Page(i));
        }
        let x = SIDE + 16.0;
        c.text(PAGES[self.prefs.page].0, r(x + 4.0, 14.0, 400.0, 28.0), 16.0, 700, WHITE, Al::L);
        c.clip(r(SIDE, 52.0, W - SIDE, H - 60.0));
        let first = c.hits.len();
        let mut p = Rows { c, x, y: 56.0 - scroll, w: W - SIDE - 32.0, accent: self.accent() };
        self.page(&mut p);
        c.pop();
        // what was scrolled out under the title must not take clicks
        for h in c.hits[first..].iter_mut() {
            let (a, b) = (h.0.y.max(52.0), (h.0.y + h.0.h).min(H - 8.0));
            h.0.y = a;
            h.0.h = (b - a).max(0.0);
        }
    }

    fn page(&self, p: &mut Rows) {
        let f = &self.conf;
        match self.prefs.page {
            0 => {
                let on = sys::autostart();
                let q = p.row("Запускать вместе с Windows", "");
                p.c.switch(q.x + q.w - 50.0, q.cy(), on, p.accent, Act::Autostart);
                p.flag("Прятать панель задач Windows", "Вернётся сама при выходе. Значки трея: стрелка в строке меню", f.hide_taskbar, |c| &mut c.hide_taskbar);
                p.pick("Лёгкий режим", if self.weak { "Для слабых ПК. Этот компьютер: слабый" } else { "Для слабых ПК. Этот компьютер: справится" }, f.eco, &["Авто", "Вкл.", "Выкл."], |c| &mut c.eco);
                p.flag("24-часовой формат", "", f.h24, |c| &mut c.h24);
                p.flag("История буфера обмена", "Только в памяти, до выхода. Пароли из менеджеров не попадают", f.clip, |c| &mut c.clip);
                p.head("Клавиши");
                p.row(&format!("Spotlight: {}", self.hotkey_name()), "");
                p.row("Экран блокировки: Ctrl+Alt+L", "");
            }
            1 => {
                p.colors("Цвет акцента", f.accent, &[0x0a84ff, 0xbf5af2, 0xff375f, 0xff9f0a, 0x30d158, 0x64d2ff, 0x8e8e93], |c| &mut c.accent);
                p.num("Затемнение стекла", f.tint, 0.05, 0.75, format!("{:.0}%", f.tint * 100.0), |c| &mut c.tint);
                let q = p.row("Тёмный режим Windows", "");
                p.c.switch(q.x + q.w - 50.0, q.cy(), self.dark, p.accent, Act::Dark);
            }
            DOCK => {
                p.flag("Показывать Dock", "Без него окна переключаются панелью задач Windows или Spotlight", f.dock, |c| &mut c.dock);
                p.num("Размер значков", f.dock_size, 32.0, 72.0, format!("{:.0}", f.dock_size), |c| &mut c.dock_size);
                p.flag("Увеличение при наведении", if self.eco() { "В лёгком режиме выключено" } else { "" }, f.dock_zoom, |c| &mut c.dock_zoom);
                p.num("Сила увеличения", f.dock_mag, 1.1, 2.0, format!("{:.1}×", f.dock_mag), |c| &mut c.dock_mag);
                p.flag("Прятать Dock", "Появляется у нижнего края экрана", f.dock_autohide, |c| &mut c.dock_autohide);
                p.flag("Показывать открытые программы", "", f.dock_running, |c| &mut c.dock_running);
            }
            3 => {
                p.flag("Цвет под окно", "Когда окно развёрнуто, строка меню берёт цвет его верхнего края", f.bar_adapt, |c| &mut c.bar_adapt);
                p.flag("Дата", "", f.bar_date, |c| &mut c.bar_date);
                p.flag("Музыка", "Щелчок ставит на паузу", f.bar_media, |c| &mut c.bar_media);
                p.flag("Раскладка", "", f.bar_lang, |c| &mut c.bar_lang);
                p.flag("Звук", "Колесо мыши над строкой меню меняет громкость", f.bar_vol, |c| &mut c.bar_vol);
                p.flag("Сеть", "", f.bar_net, |c| &mut c.bar_net);
                p.flag("Уведомления", "", f.bar_bell, |c| &mut c.bar_bell);
            }
            CC => {
                p.flag("Bluetooth", "", f.cc_bt, |c| &mut c.cc_bt);
                p.flag("Музыка", "", f.cc_media, |c| &mut c.cc_media);
                p.flag("Круглые кнопки", "Тёмный режим, не засыпать, ночной свет, блокировка, питание", f.cc_round, |c| &mut c.cc_round);
                p.flag("Яркость дисплея", "Ноутбуки и мониторы с DDC/CI", f.cc_bright, |c| &mut c.cc_bright);
            }
            WIDGETS => {
                p.flag("Погода", "", f.w_weather, |c| &mut c.w_weather);
                p.flag("Календарь", "", f.w_calendar, |c| &mut c.w_calendar);
                p.flag("Часы", "", f.w_clock, |c| &mut c.w_clock);
                p.flag("Плеер", "Кнопка в углу показывает текст песни", f.w_player, |c| &mut c.w_player);
                p.head("Погода");
                let q = p.row("Город", "Пусто: определяется по IP-адресу");
                let b = r(q.x + q.w - 212.0, q.cy() - 14.0, 200.0, 28.0);
                p.c.fill(b, 8.0, w(0.12));
                p.c.stroke(b, 8.0, if self.prefs.typing { p.accent } else { w(0.15) }, 1.2);
                let t = if self.prefs.typing { format!("{}|", f.city) } else if f.city.is_empty() { self.wx.as_ref().map(|x| x.city.clone()).unwrap_or("Автоматически".into()) } else { f.city.clone() };
                p.c.text(&t, r(b.x + 10.0, b.y, b.w - 20.0, 27.0), 12.5, 400, w(if f.city.is_empty() && !self.prefs.typing { 0.5 } else { 1.0 }), Al::L);
                p.c.hit(b, Act::City);
                p.flag("Градусы Фаренгейта", "", f.fahrenheit, |c| &mut c.fahrenheit);
            }
            6 => {
                p.head("Часы");
                let gap = 10.0;
                let bw = (p.w - 4.0 * gap) / 5.0;
                for (i, s) in crate::lock::STYLES.iter().enumerate() {
                    let b = r(p.x + i as f32 * (bw + gap), p.y, bw, 62.0);
                    p.c.fill(b, 12.0, [0.55, 0.42, 0.34, 0.55]);
                    if f.lock_style == i as u32 {
                        p.c.stroke(b, 12.0, p.accent, 2.2);
                    }
                    p.c.text_in("9:41", r(b.x, b.y, b.w, 60.0), s.1, 27.0, s.2, rgb(crate::lock::COLORS[f.lock_color as usize % 7]), Al::C, false);
                    p.c.text(["Круглый", "Обычный", "С засечками", "Узкий", "Тонкий"][i], r(b.x, b.y + 64.0, b.w, 18.0), 11.0, 500, w(0.7), Al::C);
                    p.c.hit(b, Act::Pick(|c| &mut c.lock_style, i as u32));
                }
                p.y += 92.0;
                p.num("Размер", f.lock_scale, 0.6, 1.6, format!("{:.0}%", f.lock_scale * 100.0), |c| &mut c.lock_scale);
                p.colors("Цвет", f.lock_color, &crate::lock::COLORS, |c| &mut c.lock_color);
                p.flag("Прозрачные цифры", "", f.lock_glass, |c| &mut c.lock_glass);
                p.flag("Короткая дата", "", f.lock_short_date, |c| &mut c.lock_short_date);
                p.head("Плеер");
                p.flag("Плеер под часами", "Его можно и перетащить на самом экране блокировки", f.lock_top, |c| &mut c.lock_top);
                p.flag("Фон из обложки", "Когда обложка увеличена", f.lock_album, |c| &mut c.lock_album);
                p.head("Показ");
                p.num("Включать без дела", f.lock_idle, 0.0, 30.0, if f.lock_idle < 1.0 { "Нет".into() } else { format!("{:.0} мин", f.lock_idle) }, |c| &mut c.lock_idle);
                p.button("Проверить", "Это заставка: от чужих защищает «Заблокировать Windows»", "Показать", Act::LockShow);
            }
            WALLS => {
                p.button("Папка с картинками", "Показаны «Изображения» и папка нынешних обоев", "Открыть", Act::Url("shell:My Pictures"));
                let gap = 12.0;
                let bw = (p.w - 2.0 * gap) / 3.0;
                for (i, s) in self.prefs.walls.iter().enumerate() {
                    let b = r(p.x + (i % 3) as f32 * (bw + gap), p.y + 4.0 + (i / 3) as f32 * 134.0, bw, 112.0);
                    if b.y > H || b.y + 134.0 < 52.0 {
                        continue;
                    }
                    match self.thumb(s) {
                        Some(t) => p.c.picture(&t, b, 10.0, 1.0),
                        None => p.c.fill(b, 10.0, w(0.08)),
                    }
                    if *s == self.wall_path {
                        p.c.stroke(b, 10.0, p.accent, 2.6);
                    } else if p.c.over(b) {
                        p.c.stroke(b, 10.0, w(0.6), 1.5);
                    }
                    p.c.text(s.rsplit('\\').next().unwrap_or(""), r(b.x, b.y + 113.0, bw, 17.0), 10.5, 400, w(0.6), Al::C);
                    p.c.hit(b, Act::Wall(s.clone()));
                }
            }
            _ => {
                let q = r(p.x + p.w / 2.0 - 36.0, p.y + 14.0, 72.0, 72.0);
                p.c.fill(q, 18.0, rgb(0x2f8cf0));
                crate::panels::logo(p.c, q.cx(), q.cy(), 19.0, WHITE);
                p.c.text("MacShell для Windows", r(p.x, q.y + 80.0, p.w, 26.0), 18.0, 700, WHITE, Al::C);
                p.c.text(&format!("Версия {} · Rust, Direct2D", env!("CARGO_PKG_VERSION")), r(p.x, q.y + 105.0, p.w, 18.0), 12.0, 400, w(0.6), Al::C);
                p.y += 154.0;
                p.button("Папка настроек", "%APPDATA%\\MacShell", "Открыть", Act::Run(conf::dir().to_string_lossy().into()));
                p.button("Перезапустить MacShell", "", "Перезапустить", Act::ShellRestart);
                p.button("Выйти", "Панель задач Windows вернётся", "Выйти", Act::Quit);
                p.button("По мотивам MacShell для Hyprland", "© 2026 Rickky, лицензия MIT", "GitHub", Act::Url("https://github.com/0-ss/MacShell"));
                p.row("Погода: Open-Meteo · Тексты песен: LRCLIB", "Шрифт часов: Open Runde");
            }
        }
    }

    fn thumb(&self, p: &str) -> Option<ID2D1Bitmap1> {
        if let Some(t) = self.thumbs.borrow().get(p) {
            return t.clone();
        }
        // a few at a time: decoding big pictures is the heaviest thing here
        if self.thumbs.borrow().values().filter(|v| v.is_none()).count() >= 3 {
            return None;
        }
        self.thumbs.borrow_mut().insert(p.into(), None);
        let p = p.to_string();
        job(move || {
            let i = sys::load(&p, 420).or_else(|| Some(Img { w: 1, h: 1, px: vec![40, 40, 40, 255] }));
            post(Bg::Thumb(p, i))
        });
        None
    }
}

fn walls(now: &str, dir: &str) -> Vec<String> {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let win = std::env::var("WINDIR").unwrap_or_default();
    let mut dirs = vec![now.rsplit_once('\\').map(|d| d.0.to_string()).unwrap_or_default(), dir.to_string(), format!("{home}\\Pictures"), format!("{home}\\Pictures\\Wallpapers")];
    for d in std::fs::read_dir(format!("{win}\\Web\\Wallpaper")).into_iter().flatten().flatten() {
        dirs.push(d.path().to_string_lossy().into());
    }
    let mut v: Vec<String> = vec![];
    for d in dirs.iter().filter(|d| !d.is_empty()) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path().to_string_lossy().to_string();
            let l = p.to_lowercase();
            if [".jpg", ".jpeg", ".png", ".bmp"].iter().any(|x| l.ends_with(x)) && !v.contains(&p) {
                v.push(p);
            }
        }
    }
    v.truncate(120);
    v
}
