//! Desktop widgets: weather, calendar, clock, player with lyrics.
use crate::gfx::*;
use crate::*;

const SIZE: [(f32, f32); 4] = [(344.0, 174.0), (178.0, 178.0), (178.0, 178.0), (344.0, 174.0)];
const M: f32 = 12.0;

impl App {
    /// Creates the widgets that are switched on and removes the others.
    pub fn make_widgets(&mut self) {
        let on = [self.conf.w_weather, self.conf.w_calendar, self.conf.w_clock, self.conf.w_player];
        let x = self.dw() - 344.0 - 16.0;
        let home = [(x, 34.0), (x, 196.0), (x + 166.0, 196.0), (x, 362.0)];
        for i in 0..4 {
            let k = K::Wid(i);
            if on[i] && !self.wins.contains_key(&k) {
                let (w, h) = SIZE[i];
                let p = self.conf.wpos[i].unwrap_or(home[i]);
                // a smaller screen than last time must not lose them
                let (px, py) = (p.0.clamp(0.0, (self.dw() - w).max(0.0)), p.1.clamp(28.0, (self.dh() - h).max(28.0)));
                self.make(k, px, py, w, h);
                self.reveal(k, w / 2.0, h / 2.0);
                if i == 0 {
                    bg::start_weather(self.conf.city.clone(), self.conf.fahrenheit);
                }
            } else if !on[i] {
                self.drop_win(k);
            }
        }
    }

    pub fn draw_widget(&self, c: &mut Canvas<Act>, i: usize) {
        let q = r(M, M, c.w - 2.0 * M, c.h - 2.0 * M);
        c.hit(q, Act::Drag);
        match i {
            0 => self.w_weather(c, q),
            1 => {
                c.dark(q, 24.0);
                let t = self.time();
                c.text(&MONTHS1[t.wMonth as usize - 1].to_uppercase(), r(q.x + 16.0, q.y + 9.0, q.w - 32.0, 16.0), 11.5, 700, rgb(0xff6961), Al::L);
                self.calendar(c, r(q.x + 9.0, q.y + 26.0, q.w - 18.0, q.h - 34.0), 11.0);
            }
            2 => self.w_clock(c, q),
            _ => self.w_player(c, q),
        }
    }

    fn w_weather(&self, c: &mut Canvas<Act>, q: R) {
        c.glass(q, 24.0, [0.10, 0.22, 0.42, (self.conf.tint + 0.15).min(0.9)]);
        let Some(x) = &self.wx else {
            c.text("Погода загружается…", q, 13.0, 500, w(0.8), Al::C);
            return;
        };
        c.text(&x.city, r(q.x + 18.0, q.y + 12.0, 105.0, 18.0), 13.5, 600, WHITE, Al::L);
        c.text_in(&format!("{}°", x.temp), r(q.x + 16.0, q.y + 29.0, 105.0, 46.0), Font::Ui, 38.0, 300, WHITE, Al::L, false);
        c.weather(x.code, x.day, q.x + 30.0, q.y + 91.0, 24.0);
        c.text(wx_name(x.code), r(q.x + 48.0, q.y + 82.0, 76.0, 18.0), 12.0, 600, WHITE, Al::L);
        c.text(&format!("Макс. {}°, мин. {}°", x.hi, x.lo), r(q.x + 18.0, q.y + 113.0, 120.0, 18.0), 11.0, 500, w(0.85), Al::L);
        c.fill(r(q.x + 128.0, q.y + 18.0, 1.0, q.h - 36.0), 0.0, w(0.18));
        let cw = (q.w - 128.0 - 16.0) / 4.0;
        for (i, h) in x.hours.iter().take(4).enumerate() {
            let p = q.x + 136.0 + i as f32 * cw;
            c.text(&format!("{:02}:00", h.0), r(p, q.y + 28.0, cw, 18.0), 11.0, 600, w(0.7), Al::C);
            c.weather(h.2, h.3, p + cw / 2.0, q.y + 71.0, 25.0);
            c.text(&format!("{}°", h.1), r(p, q.y + 95.0, cw, 22.0), 14.5, 600, WHITE, Al::C);
        }
    }

    fn w_clock(&self, c: &mut Canvas<Act>, q: R) {
        c.dark(q, 24.0);
        let (x, y, rad) = (q.cx(), q.cy(), q.w / 2.0 - 12.0);
        c.dot(x, y, rad, w(0.92));
        for i in 0..60 {
            let a = i as f32 * std::f32::consts::TAU / 60.0;
            let (s, k) = (a.sin(), -a.cos());
            let big = i % 5 == 0;
            let r0 = rad - if big { 8.0 } else { 5.0 };
            c.line((x + s * r0, y + k * r0), (x + s * (rad - 3.0), y + k * (rad - 3.0)), [0.1, 0.1, 0.12, if big { 0.9 } else { 0.3 }], if big { 1.8 } else { 1.0 });
        }
        for n in 1..=12 {
            let a = n as f32 * std::f32::consts::TAU / 12.0;
            c.text(&n.to_string(), r(x + a.sin() * (rad - 17.0) - 12.0, y - a.cos() * (rad - 17.0) - 9.0, 24.0, 18.0), 12.0, 600, rgb(0x1c1c22), Al::C);
        }
        let t = self.time();
        let m = t.wMinute as f32;
        let hand = |a: f32, len: f32, wd: f32| {
            let (s, k) = (a.sin(), -a.cos());
            c.line((x, y), (x + s * len, y + k * len), rgb(0x1c1c22), wd);
            c.dot(x + s * len, y + k * len, wd / 2.0, rgb(0x1c1c22));
        };
        hand((t.wHour as f32 % 12.0 + m / 60.0) * std::f32::consts::TAU / 12.0, rad * 0.48, 4.6);
        hand(m * std::f32::consts::TAU / 60.0, rad * 0.74, 3.2);
        c.dot(x, y, 4.0, rgb(0xff9f0a));
    }

    fn w_player(&self, c: &mut Canvas<Act>, q: R) {
        let a = self.art_col;
        c.glass(q, 24.0, [a[0], a[1], a[2], 0.72]);
        let m = &self.media;
        let l = if self.lyrics.is_empty() { 0.0 } else { self.w_lyrics.v };
        if l < 0.99 {
            let o = 1.0 - l;
            let p = r(q.x + 14.0, q.y + 14.0, 60.0, 60.0);
            match &self.art {
                Some(b) => c.picture(b, p, 10.0, o),
                None => {
                    c.fill(p, 10.0, w(0.14 * o));
                    c.icon('\u{E8D6}', p.cx(), p.cy(), 26.0, w(0.7 * o));
                }
            }
            c.text(if m.title.is_empty() { "Ничего не играет" } else { &m.title }, r(q.x + 86.0, q.y + 22.0, q.w - 136.0, 21.0), 15.0, 600, w(o), Al::L);
            let s = if m.album.is_empty() { m.artist.clone() } else { format!("{} — {}", m.artist, m.album) };
            c.text(&s, r(q.x + 86.0, q.y + 43.0, q.w - 104.0, 18.0), 12.5, 400, w(0.65 * o), Al::L);
            if m.dur > 0.0 {
                self.progress(c, r(q.x + 14.0, q.y + 78.0, q.w - 28.0, 16.0), o, true);
            }
        }
        if l > 0.01 {
            let z = r(q.x + 14.0, q.y + 10.0, q.w - 60.0, q.h - 58.0);
            c.clip(z);
            self.song(c, z, 26.0, 15.0, l, 26.0);
            c.pop();
        }
        self.transport(c, q.cx(), q.y + q.h - 25.0, 18.0, 56.0);
        if !self.lyrics.is_empty() {
            let b = r(q.x + q.w - 40.0, q.y + 14.0, 26.0, 26.0);
            c.dot(b.cx(), b.cy(), 13.0, w(if c.over(b) || l > 0.5 { 0.28 } else { 0.15 }));
            c.icon('\u{E8BD}', b.cx(), b.cy(), 12.0, WHITE);
            c.hit(b, Act::Lyrics);
        }
    }

    pub fn progress(&self, c: &mut Canvas<Act>, q: R, o: f32, under: bool) {
        let m = &self.media;
        let (n, d) = (m.now(), m.dur.max(1.0));
        let y = q.cy();
        c.fill(r(q.x, y - 2.0, q.w, 4.0), 2.0, w(0.22 * o));
        c.fill(r(q.x, y - 2.0, (q.w * (n / d) as f32).max(4.0), 4.0), 2.0, w(0.85 * o));
        if c.over(q) && m.seek {
            c.dot(q.x + q.w * (n / d) as f32, y, 5.0, w(o));
        }
        c.hit(q, Act::Seek);
        let ty = if under { q.y + 11.0 } else { y - 8.0 };
        let dx = if under { 0.0 } else { 42.0 };
        c.text(&mmss(n), r(q.x - dx, ty, 40.0, 16.0), 10.5, 500, w(0.6 * o), Al::L);
        c.text(&format!("−{}", mmss(d - n)), r(q.x + q.w - 40.0 + dx, ty, 40.0, 16.0), 10.5, 500, w(0.6 * o), Al::R);
    }

    /// Lines of the song around the current one, which stays at `top` below the edge of `q`.
    pub fn song(&self, c: &Canvas<Act>, q: R, step: f32, size: f32, o: f32, top: f32) {
        let at = self.line.v;
        for (i, (_, s)) in self.lyrics.iter().enumerate() {
            let d = i as f32 - at;
            let y = q.y + top + d * step;
            if y < q.y - step || y > q.y + q.h {
                continue;
            }
            let near = (1.0 - d.abs()).clamp(0.0, 1.0);
            let a = (0.22 + 0.78 * near) * (1.0 - ((d.abs() - 1.0) * 0.2).clamp(0.0, 0.85));
            c.text(s, r(q.x, y, q.w, step), size, 600, w(a * o), Al::L);
        }
    }
}

pub fn wx_name(c: i32) -> &'static str {
    match c {
        0 => "Ясно",
        1 => "Малообл.",
        2 => "Облачно",
        3 => "Пасмурно",
        45 | 48 => "Туман",
        51..=57 => "Морось",
        61..=67 | 80..=82 => "Дождь",
        71..=77 | 85 | 86 => "Снег",
        _ => "Гроза",
    }
}
