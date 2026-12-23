//! The lock screen: clock, player with a big cover and lyrics, notifications. It is a curtain, not protection;
//! the button "Заблокировать Windows" calls the real lock.
use crate::gfx::*;
use crate::*;

pub struct Lock {
    /// enlarged cover, shown lyrics, place of the player (0 bottom … 1 under the clock)
    pub big: Anim,
    pub lyr: Anim,
    top: Anim,
    pub grab: Option<f32>,
    drag: f32,
    user: String,
}
impl Default for Lock {
    fn default() -> Self {
        Lock { big: Anim::at(0.0), lyr: Anim::at(0.0), top: Anim::at(0.0), grab: None, drag: 0.0, user: std::env::var("USERNAME").unwrap_or_default() }
    }
}
impl Lock {
    pub fn tick(&mut self, dt: f32, eco: bool) -> bool {
        let a = self.big.step(dt, eco);
        let b = self.lyr.step(dt, eco);
        let c = self.top.step(dt, eco);
        let d = self.grab.is_none() && self.drag != 0.0;
        if d {
            self.drag *= (-dt * 13.0).exp();
            if self.drag.abs() < 0.5 || eco {
                self.drag = 0.0;
            }
        }
        a || b || c || d
    }
}

pub const COLORS: [u32; 7] = [0xffffff, 0xf3d9b8, 0xf2b8c6, 0xcdb8f2, 0xa9cdf5, 0xa8e0cf, 0xe8e08c];
pub const STYLES: [(&str, Font, i32); 5] = [("Rounded", Font::Round, 600), ("Classic", Font::Ui, 600), ("Serif", Font::Serif, 400), ("Tall", Font::Cond, 700), ("Thin", Font::Ui, 200)];

impl App {
    pub fn show_lock(&mut self) {
        if self.is_open(K::Lock) {
            return;
        }
        self.close_popups(None);
        self.drop_win(K::Lock);
        self.lock.big = Anim::at(0.0);
        self.lock.lyr = Anim::at(0.0);
        self.lock.top = Anim::at(self.conf.lock_top as u8 as f32);
        self.lock.drag = 0.0;
        let (w, h) = (self.dw(), self.dh());
        self.make(K::Lock, 0.0, 0.0, w, h);
        self.reveal(K::Lock, w / 2.0, h / 2.0);
        job(|| post(Bg::Notes(notes())));
    }

    pub fn lock_drag(&mut self, y: f32, done: bool) {
        let Some(g) = self.lock.grab else { return };
        let d = y - g;
        self.lock.drag = d;
        if done {
            self.lock.grab = None;
            let far = d.abs() > 90.0;
            if far && (d < 0.0) != self.conf.lock_top {
                // hand the way already travelled over to the spring
                self.conf.lock_top = d < 0.0;
                let span = self.dh() * 0.42;
                self.lock.top.v = (self.lock.top.v - d / span).clamp(0.0, 1.0);
                self.lock.drag = 0.0;
                self.lock.top.to = self.conf.lock_top as u8 as f32;
                self.save();
            }
        }
        self.dirty(K::Lock);
    }

    pub fn draw_lock(&self, c: &mut Canvas<Act>) {
        let (wd, h) = (c.w, c.h);
        let full = r(0.0, 0.0, wd, h);
        let l = &self.lock;
        let has = !self.media.title.is_empty();
        let big = if has { l.big.v } else { 0.0 };
        c.fill(full, 0.0, BLACK);
        let album = if self.conf.lock_album && self.art_soft.is_some() { big } else { 0.0 };
        if album < 1.0 {
            if let Some(b) = &self.wall_half {
                c.picture(b, full, 0.0, 1.0);
            }
        }
        if let (Some(b), true) = (&self.art_soft, album > 0.0) {
            c.picture(b, full, 0.0, album);
        }
        c.fill(full, 0.0, [0.0, 0.0, 0.0, 0.20 + 0.08 * album]);
        c.hit(full, Act::Unlock);
        c.over_art = album > 0.5;
        if let (Some(b), true) = (&self.art_back, c.over_art) {
            c.back = b.clone();
        }

        // date and clock; smaller while the cover is big
        let t = self.time();
        let date = if self.conf.lock_short_date { format!("{}, {} {}", cap(DAYS2[t.wDayOfWeek as usize]), t.wDay, MONTHS[t.wMonth as usize - 1].chars().take(3).collect::<String>()) } else { format!("{}, {} {}", cap(DAYS[t.wDayOfWeek as usize]), t.wDay, MONTHS[t.wMonth as usize - 1]) };
        let col = alpha(rgb(COLORS[self.conf.lock_color as usize % 7]), if self.conf.lock_glass { 0.55 } else { 0.96 });
        c.text(&date, r(0.0, h * 0.065, wd, 34.0), 22.0, 600, alpha(col, 0.92), Al::C);
        let st = STYLES[self.conf.lock_style as usize % 5];
        let k = self.conf.lock_scale * (1.0 - 0.38 * big);
        let ch = 118.0 * k * 1.15;
        c.text_in(&self.clock(), r(0.0, h * 0.065 + 30.0, wd, ch), st.1, (118.0 * k).round(), st.2, col, Al::C, false);

        // player
        if has {
            let shift = -250.0 * l.lyr.v;
            let cw = 330.0 + 10.0 * big;
            let x = wd / 2.0 - cw / 2.0 + shift;
            let card = 116.0;
            let low = h - 280.0 - card / 2.0;
            let high = h * 0.065 + 60.0 + 118.0 * self.conf.lock_scale;
            let side = 340.0f32.min(h * 0.36);
            let small = low + (high - low) * l.top.v;
            let mid = (h * 0.30 + side + 14.0).min(h - 210.0 - card);
            let y = small + (mid - small) * big + l.drag;
            let q = r(x, y, cw, card);
            if big < 0.5 || l.big.v == l.big.to {
                c.dark(q, 24.0);
            } else {
                c.fill(q, 24.0, [0.05, 0.06, 0.09, self.conf.tint]);
            }
            c.hit(q, Act::LockCard);
            c.fill(r(q.cx() - 14.0, q.y + 5.0, 28.0, 3.0), 1.5, w(0.35));
            // the cover flies between the card and its big place
            let a = r(q.x + 14.0, q.y + 14.0, 44.0, 44.0);
            let b = r(q.cx() - side / 2.0, q.y - side - 14.0, side, side);
            let m = |p: f32, q: f32| p + (q - p) * big;
            let p = r(m(a.x, b.x), m(a.y, b.y), m(a.w, b.w), m(a.h, b.h));
            if big > 0.05 {
                for i in 0..4 {
                    c.fill(p.inset(-(i as f32) * 4.0), 16.0 + i as f32 * 4.0, [0.0, 0.0, 0.0, 0.07 * big]);
                }
            }
            self.cover(c, p, m(8.0, 18.0));
            c.hit(p, Act::Cover);
            let tx = m(q.x + 70.0, q.x + 16.0);
            let tw = m(q.w - 84.0, q.w - 32.0);
            let al = if big > 0.5 { Al::C } else { Al::L };
            c.text(&self.media.title, r(tx, q.y + 14.0, tw, 20.0), 14.0, 600, WHITE, al);
            c.text(&self.media.artist, r(tx, q.y + 33.0, tw, 17.0), 12.0, 400, w(0.65), al);
            if self.media.dur > 0.0 {
                self.progress(c, r(q.x + 56.0, q.y + 59.0, q.w - 112.0, 16.0), 1.0, false);
            }
            self.transport(c, q.cx(), q.y + 94.0, 16.0, 46.0);
            if !self.lyrics.is_empty() {
                let b = r(q.x + q.w - 42.0, q.y + 81.0, 26.0, 26.0);
                let on = l.lyr.to > 0.5;
                c.fill(b, 8.0, w(if on { 0.92 } else if c.over(b) { 0.2 } else { 0.0 }));
                c.icon('\u{E8BD}', b.cx(), b.cy(), 13.0, if on { [0.1, 0.1, 0.1, 1.0] } else { WHITE });
                c.hit(b, Act::Lyrics);
            }
            if l.lyr.v > 0.01 {
                let z = r(wd / 2.0 - 30.0, q.y - side - 14.0, (wd / 2.0 - 40.0).min(640.0), side + 14.0 + card);
                c.clip(z);
                self.song(c, z, 46.0, 25.0, l.lyr.v, z.h * 0.36);
                c.pop();
            }
        }

        // person and the way out
        let y = h - 168.0;
        c.dot(wd / 2.0, y, 27.0, w(0.24));
        c.text(&l.user.chars().next().unwrap_or('•').to_uppercase().to_string(), r(wd / 2.0 - 27.0, y - 28.0, 54.0, 54.0), 24.0, 600, WHITE, Al::C);
        c.text(&l.user, r(0.0, y + 32.0, wd, 20.0), 14.0, 600, WHITE, Al::C);
        let b = r(wd / 2.0 - 112.0, y + 60.0, 224.0, 32.0);
        c.dark(b, 16.0);
        if c.over(b) {
            c.fill(b, 16.0, w(0.10));
        }
        c.text("Войти", b, 13.0, 600, WHITE, Al::C);
        c.hit(b, Act::Unlock);
        let b = r(wd / 2.0 - 112.0, y + 100.0, 224.0, 22.0);
        c.text("Заблокировать Windows", b, 12.0, 500, w(if c.over(b) { 1.0 } else { 0.62 }), Al::C);
        c.hit(b, Act::LockWindows);
        self.note_list(c, r(wd - 340.0, 24.0, 324.0, 4.0 * 66.0), false);
    }
}
