//! Menu bar, menus, Control Center, calendar and notifications.
use crate::bg::*;
use crate::gfx::*;
use crate::*;

pub const BAR: f32 = 28.0;
type C<'a> = Canvas<'a, Act>;

impl App {
    pub fn make_bar(&mut self) {
        let w = self.dw();
        self.make(K::Bar, 0.0, 0.0, w, BAR);
        sys::reserve(self.wins[&K::Bar].hwnd, true, self.px(BAR), self.sw, self.sh, true);
        self.reveal(K::Bar, 0.0, 0.0);
    }

    pub fn draw_bar(&self, c: &mut C) {
        // letters follow the brightness of the wallpaper under the bar
        let i = &self.wall.img;
        let n = (i.w * (i.h / 36).max(1)).max(1);
        let lum: u64 = i.px[..(n * 4).min(i.px.len())].chunks_exact(4).step_by(5).map(|p| p[0] as u64 * 11 + p[1] as u64 * 59 + p[2] as u64 * 30).sum::<u64>() * 5 / n as u64 / 100;
        let b = self.bar_col;
        let light = if b[3] > 0.5 { b[0] * 0.30 + b[1] * 0.59 + b[2] * 0.11 > 0.6 } else { lum > 165 };
        let ink = if light { [0.0, 0.0, 0.0, 0.88] } else { w(0.95) };
        let hov = alpha(ink, 0.13);
        // almost invisible, but it makes the whole strip take the mouse
        c.fill(r(0.0, 0.0, c.w, c.h), 0.0, if light { w(0.10) } else { [0.0, 0.0, 0.0, 0.10] });
        c.fill(r(0.0, 0.0, c.w, c.h), 0.0, b);
        let mid = BAR / 2.0;
        let item = |c: &mut C, x: f32, wd: f32, a: Act| {
            let q = r(x, 0.0, wd, BAR);
            if c.over(q) {
                c.fill(r(x, 3.0, wd, BAR - 6.0), 6.0, hov);
            }
            c.hit(q, a);
        };
        item(c, 8.0, 34.0, Act::LogoMenu);
        logo(c, 25.0, mid, 7.0, ink);
        let mut x = 46.0;
        let wd = c.g.measure(&self.active_name, Font::Ui, 13.5, 700).min(260.0) + 22.0;
        item(c, x, wd, Act::AppMenu);
        c.text(&self.active_name, r(x + 10.0, 0.0, wd - 18.0, BAR - 1.0), 13.5, 700, ink, Al::L);
        x += wd;
        if self.active.is_some() {
            let wd = c.g.measure("Окно", Font::Ui, 13.5, 500) + 22.0;
            item(c, x, wd, Act::WinMenu);
            c.text("Окно", r(x, 0.0, wd, BAR - 1.0), 13.5, 500, ink, Al::C);
        }

        // right side, from the edge
        let t = self.time();
        let s = if self.conf.bar_date { format!("{} {} {}  {}", cap(DAYS2[t.wDayOfWeek as usize]), t.wDay, &MONTHS[t.wMonth as usize - 1].chars().take(3).collect::<String>(), self.clock()) } else { self.clock() };
        let mut x = c.w - 10.0;
        let mut put = |c: &mut C, wd: f32, a: Act| -> f32 {
            x -= wd;
            item(c, x, wd, a);
            x
        };
        let wd = c.g.measure(&s, Font::Ui, 13.5, 600) + 20.0;
        let q = put(c, wd, Act::Open(K::Notes));
        c.text(&s, r(q, 0.0, wd, BAR - 1.0), 13.5, 600, ink, Al::C);
        let q = put(c, 32.0, Act::Open(K::Cc));
        for (dy, on) in [(-3.6, 1.0), (3.6, -1.0)] {
            c.stroke(r(q + 8.5, mid + dy - 2.6, 15.0, 5.2), 2.6, ink, 1.2);
            c.dot(q + 16.0 + on * 4.6, mid + dy, 2.5, ink);
        }
        if self.conf.bar_bell {
            let q = put(c, 28.0, Act::Open(K::Notes));
            c.icon('\u{EA8F}', q + 14.0, mid, 14.0, ink);
        }
        if let Some((p, ac)) = self.battery {
            let q = put(c, 66.0, Act::Url("ms-settings:batterysaver"));
            c.text(&format!("{p}%"), r(q, 0.0, 34.0, BAR - 1.0), 12.0, 500, ink, Al::R);
            c.stroke(r(q + 38.0, mid - 5.5, 21.0, 11.0), 3.5, alpha(ink, 0.6), 1.0);
            c.fill(r(q + 40.0, mid - 3.5, 17.0 * p as f32 / 100.0, 7.0), 1.5, if ac { rgb(0x30d158) } else if p < 20 { rgb(0xff453a) } else { ink });
            c.fill(r(q + 60.0, mid - 2.0, 1.6, 4.0), 0.8, alpha(ink, 0.6));
        }
        if self.conf.bar_net {
            let q = put(c, 28.0, Act::Url("ms-settings:network"));
            let i = if self.net.name.is_empty() { '\u{EB5E}' } else if self.net.wifi { '\u{E701}' } else { '\u{E839}' };
            c.icon(i, q + 14.0, mid, 14.0, ink);
        }
        if self.conf.bar_vol {
            let q = put(c, 28.0, Act::Mute);
            c.icon(self.vol_icon(), q + 14.0, mid, 14.0, ink);
        }
        if self.conf.bar_lang {
            let q = put(c, 32.0, Act::Layout);
            c.text(&self.layout, r(q, 0.0, 32.0, BAR - 1.0), 12.5, 600, ink, Al::C);
        }
        if self.conf.hide_taskbar {
            let q = put(c, 26.0, Act::Peek);
            c.icon('\u{E70E}', q + 13.0, mid, 10.0, ink);
        }
        if self.conf.bar_media && !self.media.title.is_empty() {
            let s = format!("{} — {}", self.media.title, self.media.artist);
            let s = s.trim_end_matches(" — ");
            let wd = c.g.measure(s, Font::Ui, 12.5, 500).min(230.0) + 40.0;
            let q = put(c, wd, Act::Toggle);
            if let Some(a) = &self.art {
                c.picture(a, r(q + 8.0, mid - 8.5, 17.0, 17.0), 4.0, 1.0);
            } else {
                c.play(q + 16.0, mid, 9.0, self.media.playing, ink);
            }
            c.text(s, r(q + 31.0, 0.0, wd - 36.0, BAR - 1.0), 12.5, 500, alpha(ink, if self.media.playing { 1.0 } else { 0.6 }), Al::L);
        }
    }

    pub fn vol_icon(&self) -> char {
        if self.mute || self.vol <= 0.0 { '\u{E74F}' } else if self.vol < 0.34 { '\u{E993}' } else if self.vol < 0.67 { '\u{E994}' } else { '\u{E995}' }
    }

    // ───────────── menus

    pub fn bar_menu(&mut self, k: K, q: R, a: &Act) {
        let ac = self.active.clone();
        let m = match a {
            Act::LogoMenu => vec![
                mi("О программе MacShell", '\u{E946}', Act::Page(prefs::ABOUT)),
                mi("Системные настройки…", '\u{E713}', Act::Open(K::Prefs)),
                mi("Параметры Windows…", '\u{E770}', Act::Url("ms-settings:")),
                mi("Диспетчер задач", '\u{E9D9}', Act::Url("taskmgr.exe")),
                sep(),
                mi("Показать панель задач Windows", '\u{E90E}', Act::Peek),
                mi("Экран блокировки", '\u{E91B}', Act::LockShow),
                mi("Заблокировать Windows", '\u{E72E}', Act::LockWindows),
                sep(),
                mi("Сон", '\u{E708}', Act::Sleep),
                mi("Перезагрузить", '\u{E777}', Act::Restart),
                mi("Выключить", '\u{E7E8}', Act::Shutdown),
                sep(),
                mi("Выйти из MacShell", '\u{E711}', Act::Quit),
            ],
            Act::PowerMenu => vec![mi("Сон", '\u{E708}', Act::Sleep), mi("Перезагрузить", '\u{E777}', Act::Restart), mi("Выключить", '\u{E7E8}', Act::Shutdown)],
            Act::AppMenu => match ac {
                Some(t) => vec![
                    mi("Свернуть", '\u{E921}', Act::WinShow(t.hwnd, SW_MINIMIZE.0)),
                    mi("Свернуть остальные", '\u{E89F}', Act::HideOthers(t.hwnd)),
                    mi("Показать файл программы", '\u{E838}', Act::Reveal(t.key.clone())),
                    sep(),
                    mi(&format!("Завершить «{}»", self.active_name), '\u{E711}', Act::CloseAll(t.key)),
                ],
                None => vec![mi("Проводник", '\u{E838}', Act::Url("explorer.exe")), mi("Сменить обои…", '\u{E771}', Act::Page(prefs::WALLS))],
            },
            _ => match ac {
                Some(t) => {
                    let h = t.hwnd;
                    vec![
                        mi("Развернуть", '\u{E922}', Act::WinShow(h, SW_MAXIMIZE.0)),
                        mi("По центру", '\u{E73F}', Act::WinTile(h, [0.15, 0.1, 0.7, 0.8])),
                        sep(),
                        mi("Левая половина", '\u{E76B}', Act::WinTile(h, [0.0, 0.0, 0.5, 1.0])),
                        mi("Правая половина", '\u{E76C}', Act::WinTile(h, [0.5, 0.0, 0.5, 1.0])),
                        mi("Верхняя половина", '\u{E70E}', Act::WinTile(h, [0.0, 0.0, 1.0, 0.5])),
                        mi("Нижняя половина", '\u{E70D}', Act::WinTile(h, [0.0, 0.5, 1.0, 0.5])),
                        sep(),
                        mi("Закрыть окно", '\u{E711}', Act::CloseWin(h)),
                    ]
                }
                None => return,
            },
        };
        let (x, y) = self.wins.get(&k).map(|w| (w.x as f32 / self.g.scale, w.y as f32 / self.g.scale)).unwrap_or_default();
        self.show_menu(m, x + q.x - 12.0, y + q.y + q.h - 8.0, false);
    }

    /// Opens a menu with its corner at (x, y); `up` puts the bottom edge there instead.
    pub fn show_menu(&mut self, m: Vec<MenuItem>, x: f32, y: f32, up: bool) {
        self.close_popups(None);
        self.drop_win(K::Menu);
        let wd = m.iter().map(|i| self.g.measure(&i.text, Font::Ui, 13.0, 400)).fold(120.0f32, f32::max).min(340.0) + 62.0 + 24.0;
        let h: f32 = m.iter().map(|i| if i.act.is_some() { 26.0 } else { 9.0 }).sum::<f32>() + 12.0 + 24.0;
        self.menu = m;
        let x = x.min(self.dw() - wd).max(-8.0);
        let y = if up { y - h } else { y };
        self.make(K::Menu, x, y, wd, h);
        self.reveal(K::Menu, 40.0, if up { h } else { 0.0 });
    }
    pub fn draw_menu(&self, c: &mut C) {
        let p = r(12.0, 12.0, c.w - 24.0, c.h - 24.0);
        c.dark(p, 12.0);
        c.fill(p, 12.0, [0.05, 0.06, 0.09, 0.30]);
        let mut y = p.y + 6.0;
        for (i, m) in self.menu.iter().enumerate() {
            if m.act.is_none() {
                c.fill(r(p.x + 14.0, y + 4.0, p.w - 28.0, 1.0), 0.0, w(0.16));
                y += 9.0;
                continue;
            }
            let q = r(p.x + 5.0, y, p.w - 10.0, 26.0);
            if c.over(q) {
                c.fill(q, 7.0, self.accent());
            }
            c.icon(m.icon, q.x + 17.0, q.cy(), 13.0, w(0.9));
            c.text(&m.text, r(q.x + 34.0, y, q.w - 40.0, 25.0), 13.0, 400, WHITE, Al::L);
            c.hit(q, Act::Item(i));
            y += 26.0;
        }
    }

    // ───────────── control center

    pub fn show_cc(&mut self) {
        self.close_popups(Some(K::Cc));
        self.drop_win(K::Cc);
        let h = 24.0 + 268.0 + if self.conf.cc_round { 66.0 } else { 0.0 } + if self.conf.cc_bright { 72.0 } else { 0.0 } + 36.0;
        let x = self.dw() - 344.0;
        self.make(K::Cc, x, BAR - 4.0, 344.0, h);
        self.reveal(K::Cc, 280.0, 0.0);
        self.dark = sys::dark_mode();
        job(|| post(Bg::Net(sys::net())));
        if self.conf.cc_bright {
            job(|| post(Bg::Bright(sys::brightness(None))));
        }
    }

    pub fn draw_cc(&self, c: &mut C) {
        let blue = self.accent();
        let (x, wd) = (12.0, c.w - 24.0);
        let half = (wd - 10.0) / 2.0;
        let mut y = 12.0;
        let pill = |c: &mut C, q: R, ic: char, t: &str, s: &str, on: bool, col: Rgba, a: Act| {
            c.dark(q, q.h / 2.0);
            if c.over(q) {
                c.fill(q, q.h / 2.0, w(0.07));
            }
            c.dot(q.x + 29.0, q.cy(), 18.0, if on { col } else { w(0.16) });
            c.icon(ic, q.x + 29.0, q.cy(), 16.0, WHITE);
            c.text(t, r(q.x + 55.0, q.cy() - 17.0, q.w - 64.0, 17.0), 13.0, 600, WHITE, Al::L);
            c.text(s, r(q.x + 55.0, q.cy() - 1.0, q.w - 64.0, 16.0), 11.5, 400, w(0.65), Al::L);
            c.hit(q, a);
        };
        let onoff = |v: bool| if v { "Включено" } else { "Выключено" };
        let left = if self.conf.cc_media { half } else { wd };
        let online = !self.net.name.is_empty();
        if self.net.wifi_on.is_some() {
            let on = self.net.wifi_on == Some(true);
            pill(c, r(x, y, left, 58.0), '\u{E701}', "Wi-Fi", if on && self.net.wifi { &self.net.name } else { onoff(on) }, on, blue, Act::Wifi);
        } else {
            pill(c, r(x, y, left, 58.0), '\u{E839}', "Сеть", if online { &self.net.name } else { "Нет подключения" }, online, blue, Act::Wifi);
        }
        let bt = self.net.bt_on;
        if self.conf.cc_bt {
            pill(c, r(x, y + 68.0, left, 58.0), '\u{E702}', "Bluetooth", bt.map(onoff).unwrap_or("Нет адаптера"), bt == Some(true), blue, Act::Bt);
        } else {
            pill(c, r(x, y + 68.0, left, 58.0), '\u{E91B}', "Обои", "Сменить", false, blue, Act::Page(prefs::WALLS));
        }
        if self.conf.cc_media {
            let q = r(x + half + 10.0, y, half, 126.0);
            c.dark(q, 24.0);
            self.cover(c, r(q.x + 13.0, q.y + 12.0, 46.0, 46.0), 9.0);
            let none = self.media.title.is_empty();
            c.text(if none { "Ничего не играет" } else { &self.media.title }, r(q.x + 13.0, q.y + 60.0, q.w - 24.0, 18.0), 13.0, 600, WHITE, Al::L);
            c.text(&self.media.artist, r(q.x + 13.0, q.y + 76.0, q.w - 24.0, 16.0), 11.5, 400, w(0.65), Al::L);
            self.transport(c, q.cx(), q.y + 107.0, 15.0, 38.0);
        }
        y += 136.0;
        pill(c, r(x, y, half, 58.0), '\u{EC48}', "Лёгкий режим", if self.conf.eco == 0 && self.eco() { "Авто" } else { onoff(self.eco()) }, self.eco(), rgb(0x30d158), Act::Eco);
        pill(c, r(x + half + 10.0, y, half, 58.0), '\u{E722}', "Снимок", "Область экрана", false, blue, Act::Shot);
        y += 68.0;
        if self.conf.cc_round {
            let st = (wd - 5.0 * 56.0) / 4.0;
            let l = [
                ('\u{E793}', self.dark, Act::Dark),
                ('\u{EC32}', self.awake, Act::Awake),
                ('\u{E708}', false, Act::Url("ms-settings:nightlight")),
                ('\u{E72E}', false, Act::LockShow),
                ('\u{E7E8}', false, Act::PowerMenu),
            ];
            let tips = ["Тёмный режим", "Не засыпать", "Ночной свет", "Блокировка", "Питание"];
            for (i, (ic, on, a)) in l.into_iter().enumerate() {
                let q = r(x + i as f32 * (56.0 + st), y, 56.0, 56.0);
                c.dark(q, 28.0);
                c.dot(q.cx(), q.cy(), 18.0, if on { blue } else { w(if c.over(q) { 0.26 } else { 0.14 }) });
                c.icon(ic, q.cx(), q.cy(), 16.0, WHITE);
                if c.over(q) {
                    c.text(tips[i], r(x, c.h - 40.0, wd - 120.0, 26.0), 12.0, 400, w(0.8), Al::L);
                }
                c.hit(q, a);
            }
            y += 66.0;
        }
        let q = r(x, y, wd, 62.0);
        c.dark(q, 22.0);
        c.text("Звук", r(x + 16.0, y + 7.0, 100.0, 18.0), 12.5, 600, WHITE, Al::L);
        c.icon(self.vol_icon(), x + 24.0, y + 41.0, 14.0, w(0.9));
        c.hit(r(x + 10.0, y + 28.0, 30.0, 26.0), Act::Mute);
        c.slider(r(x + 46.0, y + 30.0, wd - 98.0, 22.0), if self.mute { 0.0 } else { self.vol }, WHITE, false, Act::Volume);
        c.text(&format!("{}", (self.vol * 100.0).round()), r(x + wd - 46.0, y + 31.0, 32.0, 20.0), 12.0, 500, w(0.8), Al::R);
        y += 72.0;
        if self.conf.cc_bright {
            let q = r(x, y, wd, 62.0);
            c.dark(q, 22.0);
            c.text("Дисплей", r(x + 16.0, y + 7.0, 100.0, 18.0), 12.5, 600, WHITE, Al::L);
            c.icon('\u{E706}', x + 24.0, y + 41.0, 14.0, w(0.9));
            match self.bright {
                Some(b) => {
                    c.slider(r(x + 46.0, y + 30.0, wd - 98.0, 22.0), b, WHITE, false, Act::Bright);
                    c.text(&format!("{}", (b * 100.0).round()), r(x + wd - 46.0, y + 31.0, 32.0, 20.0), 12.0, 500, w(0.8), Al::R);
                }
                None => c.text("Монитор не даёт менять яркость", r(x + 46.0, y + 31.0, wd - 60.0, 20.0), 12.0, 400, w(0.6), Al::L),
            }
            y += 72.0;
        }
        let q = r(x + wd - 110.0, y, 110.0, 26.0);
        c.dark(q, 13.0);
        c.text("Настроить", r(q.x, q.y, q.w, 25.0), 12.0, 500, WHITE, Al::C);
        c.hit(q, Act::Page(prefs::CC));
    }

    pub fn cover(&self, c: &C, q: R, rad: f32) {
        match &self.art {
            Some(a) => c.picture(a, q, rad, 1.0),
            None => {
                c.fill(q, rad, w(0.14));
                c.icon('\u{E8D6}', q.cx(), q.cy(), q.w * 0.42, w(0.7));
            }
        }
    }
    pub fn transport(&self, c: &mut C, cx: f32, cy: f32, s: f32, gap: f32) {
        let dim = |c: &C, q: R| if c.over(q) { 1.0 } else { 0.88 };
        let q = r(cx - gap - 16.0, cy - 15.0, 32.0, 30.0);
        c.skip(cx - gap, cy, s, -1.0, w(dim(c, q)));
        c.hit(q, Act::Prev);
        let q = r(cx + gap - 16.0, cy - 15.0, 32.0, 30.0);
        c.skip(cx + gap, cy, s, 1.0, w(dim(c, q)));
        c.hit(q, Act::Next);
        let q = r(cx - 16.0, cy - 15.0, 32.0, 30.0);
        c.play(cx, cy, s * 1.12, self.media.playing, w(dim(c, q)));
        c.hit(q, Act::Toggle);
    }

    // ───────────── calendar and notifications

    pub fn show_notes(&mut self) {
        self.close_popups(Some(K::Notes));
        self.drop_win(K::Notes);
        let (x, h) = (self.dw() - 344.0, (self.dh() - BAR - 110.0).min(760.0));
        self.make(K::Notes, x, BAR - 4.0, 344.0, h);
        self.reveal(K::Notes, 300.0, 0.0);
        job(|| post(Bg::Notes(notes())));
    }
    pub fn draw_notes(&self, c: &mut C) {
        let q = r(12.0, 12.0, c.w - 24.0, 250.0);
        c.dark(q, 24.0);
        let t = self.time();
        c.text(&format!("{}, {} {}", cap(DAYS[t.wDayOfWeek as usize]), t.wDay, MONTHS[t.wMonth as usize - 1]), r(q.x + 18.0, q.y + 10.0, q.w - 36.0, 22.0), 14.0, 600, WHITE, Al::L);
        self.calendar(c, r(q.x + 14.0, q.y + 40.0, q.w - 28.0, q.h - 52.0), 12.5);
        let y = q.y + q.h + 12.0;
        let room = r(12.0, y, c.w - 24.0, c.h - y - 8.0);
        self.note_list(c, room, true);
    }
    pub fn note_list(&self, c: &mut C, q: R, hint: bool) {
        let mut y = q.y;
        match &self.notes {
            Some(l) => {
                if l.is_empty() && hint {
                    let p = r(q.x, y, q.w, 44.0);
                    c.dark(p, 20.0);
                    c.text("Нет уведомлений", p, 12.5, 500, w(0.75), Al::C);
                }
                for n in l {
                    if y + 60.0 > q.y + q.h {
                        break;
                    }
                    let p = r(q.x, y, q.w, 58.0);
                    c.dark(p, 18.0);
                    let col = [0x5865f2, 0xff9f0a, 0x30d158, 0xff375f, 0x0a84ff, 0xbf5af2][n.app.bytes().map(|b| b as usize).sum::<usize>() % 6];
                    c.fill(r(p.x + 12.0, y + 14.0, 30.0, 30.0), 8.0, rgb(col));
                    c.text(&n.app.chars().next().unwrap_or('•').to_uppercase().to_string(), r(p.x + 12.0, y + 13.0, 30.0, 30.0), 15.0, 700, WHITE, Al::C);
                    c.text(if n.title.is_empty() { &n.app } else { &n.title }, r(p.x + 52.0, y + 10.0, p.w - 118.0, 18.0), 12.5, 600, WHITE, Al::L);
                    c.text(if n.body.is_empty() { &n.app } else { &n.body }, r(p.x + 52.0, y + 28.0, p.w - 66.0, 18.0), 12.0, 400, w(0.72), Al::L);
                    let ago = if n.mins < 1 { "сейчас".into() } else if n.mins < 60 { format!("{} мин", n.mins) } else if n.mins < 1440 { format!("{} ч", n.mins / 60) } else { format!("{} д", n.mins / 1440) };
                    c.text(&ago, r(p.x + p.w - 64.0, y + 10.0, 52.0, 18.0), 11.0, 400, w(0.55), Al::R);
                    y += 66.0;
                }
            }
            None if hint => {
                let p = r(q.x, y, q.w, 62.0);
                c.dark(p, 20.0);
                c.text_in("Чтобы видеть уведомления здесь, разрешите к ним доступ", r(p.x + 16.0, y + 12.0, p.w - 130.0, 44.0), Font::Ui, 12.0, 400, w(0.8), Al::L, true);
                let b = r(p.x + p.w - 100.0, y + 17.0, 86.0, 28.0);
                c.fill(b, 14.0, self.accent());
                c.text("Открыть", b, 12.0, 600, WHITE, Al::C);
                c.hit(b, Act::Allow);
            }
            None => {}
        }
    }

    pub fn calendar(&self, c: &C, q: R, size: f32) {
        let t = self.time();
        let (yy, mm, dd) = (t.wYear as i32, t.wMonth as i32, t.wDay as i32);
        let days = match mm {
            2 if yy % 4 == 0 && (yy % 100 != 0 || yy % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        // Monday first
        let first = (t.wDayOfWeek as i32 + 6 - (dd - 1) % 7 + 7) % 7;
        let rows = (first + days + 6) / 7;
        let (cw, ch) = (q.w / 7.0, q.h / (rows + 1) as f32);
        for (i, d) in ["П", "В", "С", "Ч", "П", "С", "В"].iter().enumerate() {
            c.text(d, r(q.x + i as f32 * cw, q.y, cw, ch), size * 0.88, 600, w(0.5), Al::C);
        }
        for d in 1..=days {
            let n = first + d - 1;
            let p = r(q.x + (n % 7) as f32 * cw, q.y + (n / 7 + 1) as f32 * ch, cw, ch);
            if d == dd {
                c.dot(p.cx(), p.cy(), (ch.min(cw) * 0.5).min(size), rgb(0xff453a));
            }
            c.text(&d.to_string(), r(p.x, p.y - 0.5, cw, ch), size, if d == dd { 700 } else { 500 }, w(if n % 7 > 4 && d != dd { 0.6 } else { 1.0 }), Al::C);
        }
    }
}

/// Our own mark: four rounded panes.
pub fn logo(c: &C, cx: f32, cy: f32, s: f32, ink: Rgba) {
    let k = s * 0.92;
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let q = r(cx + if x < 0.0 { -s } else { s - k }, cy + if y < 0.0 { -s } else { s - k }, k, k);
        c.fill(q, if x * y < 0.0 { k / 2.0 } else { s * 0.24 }, ink);
    }
}
