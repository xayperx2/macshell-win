//! Spotlight: programs, files, windows, clipboard, emoji, and a calculator.
use crate::gfx::*;
use crate::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;

#[derive(Default)]
pub struct Spot {
    pub text: String,
    pub tab: usize,
    sel: usize,
    first: usize,
    rows: Vec<Row>,
    apps: Vec<(String, String)>,
    files: Vec<String>,
    pub clips: Vec<String>,
    wins: Vec<sys::Task>,
}
struct Row {
    icon: String,
    glyph: char,
    title: String,
    sub: String,
    go: Go,
}
#[derive(Clone)]
enum Go {
    Open(String),
    Win(isize),
    Paste(String),
    Copy(String),
}

const TABS: [(char, &str); 5] = [('\u{E8D2}', "Программы"), ('\u{E838}', "Файлы"), ('\u{E81E}', "Окна"), ('\u{E77F}', "Буфер обмена"), ('\u{E76E}', "Эмодзи")];
const SHOWN: usize = 8;
const ROW: f32 = 44.0;
const COLS: usize = 10;

const EMOJI: &str = "😀 улыбка радость|😁 улыбка зубы|😂 смех слёзы|🤣 смех ржу|😊 улыбка мило|😇 ангел|🙂 улыбка|😉 подмигивание|😍 влюблён сердце|🥰 любовь сердце|😘 поцелуй|😋 вкусно|😜 язык|🤪 безумный|🤔 думаю|🤨 бровь|😐 нейтрально|😑 без слов|😶 молчу|🙄 закатил глаза|😏 ухмылка|😬 неловко|😌 спокойно|😴 сон|🤤 слюни|😷 маска болею|🤒 температура|🤯 взрыв мозг|🥳 праздник|😎 круто очки|🤓 ботан|😕 растерян|😟 волнуюсь|😮 ого|😳 смущён|🥺 прошу|😢 плачу грусть|😭 рыдаю|😱 ужас крик|😤 злюсь пар|😡 злой|🤬 мат ругаюсь|😈 дьявол|💀 череп смерть|💩 какашка|🤡 клоун|👻 привидение|👽 пришелец|🤖 робот|😺 кот|❤️ сердце любовь красное|🧡 сердце оранжевое|💛 сердце жёлтое|💚 сердце зелёное|💙 сердце синее|💜 сердце фиолетовое|🖤 сердце чёрное|💔 разбитое сердце|💯 сто|💥 взрыв|💦 капли|👋 привет рука|👌 ок|✌️ победа мир|🤞 пальцы удача|🤙 позвони|👈 влево|👉 вправо|👆 вверх|👇 вниз|👍 лайк палец вверх|👎 дизлайк|✊ кулак|👏 аплодисменты|🙌 ура руки|🤝 рукопожатие|🙏 спасибо прошу|💪 сила мышца|👀 глаза|🧠 мозг|🐶 собака|🐱 кошка|🦊 лиса|🐻 медведь|🐼 панда|🐸 лягушка|🐵 обезьяна|🦄 единорог|🐝 пчела|🌸 цветок|🌹 роза|🌲 ёлка|🌞 солнце|🌙 луна|⭐ звезда|🌈 радуга|🔥 огонь|❄️ снежинка|☔ дождь зонт|🍎 яблоко|🍕 пицца|🍔 бургер|🍟 картошка|🍣 суши|🍰 торт|🍫 шоколад|☕ кофе|🍺 пиво|🍷 вино|⚽ футбол|🏀 баскетбол|🎮 игра геймпад|🎲 кубик|🎧 наушники музыка|🎵 нота музыка|🎬 кино|🎁 подарок|🎄 ёлка новый год|🎉 праздник хлопушка|🎂 торт день рождения|🚗 машина|🏎️ гонка машина|✈️ самолёт|🚀 ракета|🏠 дом|💻 ноутбук|📱 телефон|💡 идея лампа|📌 закрепить|📎 скрепка|✏️ карандаш|📅 календарь|⏰ будильник|🔒 замок|🔑 ключ|💰 деньги|💸 деньги|✅ готово да|❌ нет крест|❗ важно|❓ вопрос|⚠️ внимание|➡️ стрелка|🇷🇺 флаг россия|🇺🇦 флаг украина|🇺🇸 флаг сша";

impl Spot {
    pub fn close(&mut self) {
        self.rows.clear();
        self.files = vec![];
        self.wins.clear();
    }

    /// Copied text, kept only in memory. Password managers mark theirs, and those are left out.
    pub fn clip_changed(&mut self, hub: HWND) {
        unsafe {
            let secret = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
            if IsClipboardFormatAvailable(secret).is_ok() {
                return;
            }
            let Some(s) = clip_get(hub) else { return };
            if s.trim().is_empty() || s.len() > 200_000 {
                return;
            }
            self.clips.retain(|c| *c != s);
            self.clips.insert(0, s);
            self.clips.truncate(40);
        }
    }
}

fn clip_get(h: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(h)).ok()?;
        let s = GetClipboardData(13).ok().and_then(|d| {
            let g = HGLOBAL(d.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let max = GlobalSize(g) / 2;
            let v = std::slice::from_raw_parts(p, max);
            let s = String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(max)]);
            let _ = GlobalUnlock(g);
            Some(s)
        });
        let _ = CloseClipboard();
        s
    }
}
fn clip_set(h: HWND, s: &str) {
    let v = sys::wide(s);
    unsafe {
        if OpenClipboard(Some(h)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, v.len() * 2) {
            let p = GlobalLock(g) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len());
                let _ = GlobalUnlock(g);
                let _ = SetClipboardData(13, Some(HANDLE(g.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

/// How well a name fits the words typed: smaller is better.
fn score(name: &str, q: &str) -> Option<usize> {
    let n = name.to_lowercase();
    if n.starts_with(q) {
        return Some(n.len());
    }
    if n.split([' ', '-', '_', '.', '(']).any(|w| w.starts_with(q)) {
        return Some(1000 + n.len());
    }
    q.split_whitespace().all(|w| n.contains(w)).then_some(2000 + n.len())
}

impl App {
    pub fn show_spot(&mut self, tab: usize) {
        self.close_popups(Some(K::Spot));
        self.drop_win(K::Spot);
        self.spot.text.clear();
        self.spot.tab = tab.min(4);
        self.spot.wins = sys::tasks();
        let w = 760.0;
        let (x, y) = ((self.dw() - w) / 2.0, self.dh() * 0.17);
        job(|| post(Bg::Apps(sys::apps())));
        if self.spot.tab == 1 {
            job(|| post(Bg::Files(sys::files())));
        }
        self.spot_find();
        self.make(K::Spot, x, y, w, 80.0 + ROW * SHOWN as f32 + 44.0);
        self.reveal(K::Spot, w / 2.0, 30.0);
    }
    pub fn spot_apps(&mut self, a: Vec<(String, String)>) {
        self.spot.apps = a;
        self.spot_find();
    }
    pub fn spot_files(&mut self, f: Vec<String>) {
        if self.is_open(K::Spot) {
            self.spot.files = f;
            self.spot_find();
        }
    }
    pub fn spot_tab(&mut self, i: usize) {
        self.spot.tab = i;
        if i == 1 && self.spot.files.is_empty() {
            job(|| post(Bg::Files(sys::files())));
        }
        self.spot_find();
    }

    fn spot_find(&mut self) {
        let s = &mut self.spot;
        let q = s.text.trim().to_lowercase();
        let mut v = vec![];
        let row = |icon: &str, glyph, title: &str, sub: String, go| Row { icon: icon.into(), glyph, title: title.into(), sub, go };
        match s.tab {
            0 => {
                if let Some(n) = calc(&q) {
                    let t = format!("{}", (n * 1e10).round() / 1e10);
                    v.push(row("", '\u{E8EF}', &format!("= {t}"), "Скопировать результат".into(), Go::Copy(t)));
                }
                let mut l: Vec<_> = s.apps.iter().filter_map(|a| score(&a.0, &q).map(|k| (k, a))).collect();
                if !q.is_empty() {
                    l.sort_by_key(|a| a.0);
                    l.truncate(40);
                }
                v.extend(l.iter().map(|(_, a)| row(&a.1, ' ', &a.0, String::new(), Go::Open(a.1.clone()))));
                if !q.is_empty() {
                    let t = s.text.trim().to_string();
                    let u: String = t.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                    v.push(row("", '\u{E774}', &format!("Искать «{t}» в интернете"), String::new(), Go::Open(format!("https://www.google.com/search?q={u}"))));
                }
            }
            1 => {
                let name = |p: &str| p.rsplit('\\').next().unwrap_or("").to_string();
                if !q.is_empty() {
                    let mut l: Vec<_> = s.files.iter().filter_map(|f| score(&name(f), &q).map(|k| (k, f))).collect();
                    l.sort_by_key(|a| a.0);
                    v.extend(l.iter().take(40).map(|(_, f)| row(f, ' ', &name(f), f.rsplit_once('\\').map(|x| x.0.to_string()).unwrap_or_default(), Go::Open(f.to_string()))));
                }
            }
            2 => v.extend(s.wins.iter().filter(|t| q.is_empty() || score(&t.title, &q).is_some()).map(|t| row(&t.key, ' ', &t.title, String::new(), Go::Win(t.hwnd)))),
            3 => v.extend(s.clips.iter().filter(|t| q.is_empty() || t.to_lowercase().contains(&q)).map(|t| {
                let one: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
                row("", '\u{E8C8}', &one, String::new(), Go::Paste(t.clone()))
            })),
            _ => v.extend(EMOJI.split('|').filter_map(|e| e.split_once(' ')).filter(|(_, n)| q.is_empty() || n.contains(&q)).map(|(e, n)| row("", ' ', e, n.into(), Go::Paste(e.into())))),
        }
        s.rows = v;
        s.sel = 0;
        s.first = 0;
        self.dirty(K::Spot);
    }

    pub fn spot_move(&mut self, d: i32) {
        let s = &mut self.spot;
        if s.rows.is_empty() {
            return;
        }
        s.sel = (s.sel as i32 + d).clamp(0, s.rows.len() as i32 - 1) as usize;
        if s.tab == 4 {
            let r = s.sel / COLS;
            s.first = s.first.clamp(r.saturating_sub(5), r);
        } else {
            s.first = s.first.clamp((s.sel + 1).saturating_sub(SHOWN), s.sel);
        }
        self.dirty(K::Spot);
    }
    pub fn spot_key(&mut self, v: VIRTUAL_KEY) {
        let grid = self.spot.tab == 4;
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        match v {
            VK_ESCAPE => self.close(K::Spot),
            VK_DOWN => self.spot_move(if grid { COLS as i32 } else { 1 }),
            VK_UP => self.spot_move(if grid { -(COLS as i32) } else { -1 }),
            VK_RIGHT if grid => self.spot_move(1),
            VK_LEFT if grid => self.spot_move(-1),
            VK_NEXT => self.spot_move(SHOWN as i32),
            VK_PRIOR => self.spot_move(-(SHOWN as i32)),
            VK_TAB => self.spot_tab((self.spot.tab + 1) % 5),
            VK_RETURN => self.spot_run(self.spot.sel),
            VK_V if ctrl => {
                if let Some(s) = clip_get(self.hub) {
                    self.spot.text.extend(s.chars().filter(|c| !c.is_control()).take(200));
                    self.spot_find();
                }
            }
            VK_A | VK_X if ctrl => {
                self.spot.text.clear();
                self.spot_find();
            }
            _ => {}
        }
    }
    pub fn spot_char(&mut self, c: char) {
        match c {
            '\u{8}' => drop(self.spot.text.pop()),
            // Ctrl+Backspace: the last word
            '\u{7f}' => {
                let t = self.spot.text.trim_end();
                self.spot.text = t.rfind(' ').map(|i| t[..=i].to_string()).unwrap_or_default();
            }
            c if !c.is_control() => self.spot.text.push(c),
            _ => return,
        }
        self.spot_find();
    }
    pub fn spot_run(&mut self, i: usize) {
        let Some(go) = self.spot.rows.get(i).map(|r| r.go.clone()) else { return };
        self.close(K::Spot);
        match go {
            Go::Open(p) => {
                job(move || sys::open(&p));
            }
            Go::Win(h) => sys::activate(h),
            Go::Copy(s) => clip_set(self.hub, &s),
            Go::Paste(s) => {
                clip_set(self.hub, &s);
                if let Some(a) = &self.active {
                    sys::activate(a.hwnd);
                    self.paste_soon();
                }
            }
        }
    }

    pub fn draw_spot(&self, c: &mut Canvas<Act>) {
        let s = &self.spot;
        let ink = [0.08, 0.09, 0.12, 1.0];
        let q = r(12.0, 12.0, 450.0, 48.0);
        c.glass(q, 24.0, [1.0, 1.0, 1.0, 0.72]);
        c.icon('\u{E721}', q.x + 25.0, q.cy(), 16.0, alpha(ink, 0.7));
        if s.text.is_empty() {
            c.text(TABS[s.tab].1, r(q.x + 50.0, q.y, 380.0, 46.0), 19.0, 400, alpha(ink, 0.42), Al::L);
        }
        // the end of a long text stays visible
        let tw = c.g.measure(&s.text, Font::Ui, 19.0, 400);
        let off = (tw - 375.0).max(0.0);
        c.clip(r(q.x + 48.0, q.y, 388.0, q.h));
        c.text(&s.text, r(q.x + 50.0 - off, q.y, tw + 20.0, 46.0), 19.0, 400, ink, Al::L);
        c.pop();
        c.fill(r(q.x + 50.0 + tw - off, q.y + 13.0, 1.6, 22.0), 0.8, self.accent());
        c.hit(q, Act::Nothing);
        for (i, t) in TABS.iter().enumerate() {
            let b = r(474.0 + i as f32 * 56.0, 12.0, 48.0, 48.0);
            let on = i == s.tab;
            c.glass(b, 24.0, if on { [1.0, 1.0, 1.0, 0.72] } else { [0.55, 0.62, 0.75, 0.35] });
            c.icon(t.0, b.cx(), b.cy(), 18.0, alpha(ink, if on || c.over(b) { 1.0 } else { 0.75 }));
            c.hit(b, Act::Tab(i));
        }
        let hint = match s.tab {
            1 if s.text.is_empty() => "Введите имя файла",
            3 if s.clips.is_empty() => "Скопированный текст появится здесь",
            _ if s.rows.is_empty() && !(s.tab == 0 && s.apps.is_empty()) => "Ничего не найдено",
            _ => "",
        };
        let n = s.rows.len().min(SHOWN);
        let h = if !hint.is_empty() { 52.0 } else if s.tab == 4 { 6.0 * 48.0 + 16.0 } else { n as f32 * ROW + 12.0 };
        if n == 0 && hint.is_empty() {
            return;
        }
        let p = r(12.0, 72.0, 736.0, h);
        c.dark(p, 22.0);
        c.fill(p, 22.0, [0.05, 0.06, 0.09, 0.30]);
        c.hit(p, Act::Nothing);
        if !hint.is_empty() {
            c.text(hint, p, 14.0, 400, w(0.7), Al::C);
            return;
        }
        if s.tab == 4 {
            let cw = (p.w - 16.0) / COLS as f32;
            for (i, e) in s.rows.iter().enumerate().skip(s.first * COLS).take(6 * COLS) {
                let k = i - s.first * COLS;
                let b = r(p.x + 8.0 + (k % COLS) as f32 * cw, p.y + 8.0 + (k / COLS) as f32 * 48.0, cw, 48.0);
                if i == s.sel || c.over(b) {
                    c.fill(b.inset(2.0), 12.0, w(if i == s.sel { 0.24 } else { 0.12 }));
                }
                c.text(&e.title, b, 26.0, 400, WHITE, Al::C);
                c.hit(b, Act::Row(i));
            }
            return;
        }
        for (k, (i, e)) in s.rows.iter().enumerate().skip(s.first).take(SHOWN).enumerate() {
            let b = r(p.x + 6.0, p.y + 6.0 + k as f32 * ROW, p.w - 12.0, ROW);
            if i == s.sel {
                c.fill(b, 14.0, self.accent());
            } else if c.over(b) {
                c.fill(b, 14.0, w(0.10));
            }
            let ic = r(b.x + 12.0, b.y + 8.0, 28.0, 28.0);
            if e.icon.is_empty() {
                c.icon(e.glyph, ic.cx(), ic.cy(), 18.0, WHITE);
            } else if let Some(b) = self.icon(&e.icon) {
                c.image(&b, ic, 1.0);
            }
            if e.sub.is_empty() {
                c.text(&e.title, r(b.x + 52.0, b.y, b.w - 66.0, ROW - 2.0), 14.5, 500, WHITE, Al::L);
            } else {
                c.text(&e.title, r(b.x + 52.0, b.y + 4.0, b.w - 66.0, 20.0), 14.0, 500, WHITE, Al::L);
                c.text(&e.sub, r(b.x + 52.0, b.y + 22.0, b.w - 66.0, 16.0), 11.0, 400, w(0.65), Al::L);
            }
            c.hit(b, Act::Row(i));
        }
    }
}

/// A small calculator: + − * / ^ % ( ). None when the text is not a sum.
pub fn calc(s: &str) -> Option<f64> {
    let s: Vec<char> = s.replace(',', ".").replace(['×', 'х'], "*").replace('÷', "/").chars().filter(|c| !c.is_whitespace()).collect();
    if !s.iter().any(|c| c.is_ascii_digit()) || !s.iter().skip(1).any(|c| "+-*/^%".contains(*c)) {
        return None;
    }
    fn sum(s: &[char], i: &mut usize, d: u32) -> Option<f64> {
        let mut v = mul(s, i, d)?;
        while let Some(c @ ('+' | '-')) = s.get(*i) {
            *i += 1;
            let n = mul(s, i, d)?;
            v = if *c == '+' { v + n } else { v - n };
        }
        Some(v)
    }
    fn mul(s: &[char], i: &mut usize, d: u32) -> Option<f64> {
        let mut v = pow(s, i, d)?;
        while let Some(c @ ('*' | '/')) = s.get(*i) {
            *i += 1;
            let n = pow(s, i, d)?;
            v = if *c == '*' { v * n } else { v / n };
        }
        Some(v)
    }
    fn pow(s: &[char], i: &mut usize, d: u32) -> Option<f64> {
        if d > 60 {
            return None;
        }
        if s.get(*i) == Some(&'-') {
            *i += 1;
            return Some(-pow(s, i, d + 1)?);
        }
        let mut v = if s.get(*i) == Some(&'(') {
            *i += 1;
            let v = sum(s, i, d + 1)?;
            if s.get(*i) != Some(&')') {
                return None;
            }
            *i += 1;
            v
        } else {
            let a = *i;
            while s.get(*i).map(|c| c.is_ascii_digit() || *c == '.').unwrap_or(false) {
                *i += 1;
            }
            s[a..*i].iter().collect::<String>().parse().ok()?
        };
        if s.get(*i) == Some(&'%') {
            *i += 1;
            v /= 100.0;
        }
        if s.get(*i) == Some(&'^') {
            *i += 1;
            v = v.powf(pow(s, i, d + 1)?);
        }
        Some(v)
    }
    let mut i = 0;
    let v = sum(&s, &mut i, 0)?;
    (i == s.len() && v.is_finite()).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sums() {
        assert_eq!(calc("2+2*2"), Some(6.0));
        assert_eq!(calc("(2+2)*2"), Some(8.0));
        assert_eq!(calc("-3 + 5"), Some(2.0));
        assert_eq!(calc("2^3^2"), Some(512.0));
        assert_eq!(calc("200*15%"), Some(30.0));
        assert_eq!(calc("1,5*2"), Some(3.0));
        for bad in ["", "7", "2+", "(2+3", "1/0", "c++", "7-zip", "2024"] {
            assert_eq!(calc(bad), None, "{bad}");
        }
    }
    #[test]
    fn lyrics() {
        let l = bg::lrc("[00:10.50]b\n[ar:x]\n[00:01.00][00:20.00]a\n[00:30.00]\nплохая [строка");
        assert_eq!(l.iter().map(|x| x.0).collect::<Vec<_>>(), [1.0, 10.5, 20.0, 30.0]);
        assert_eq!(l[3].1, "♪");
        assert_eq!(bg::clean("Erika - I Don't Know (Official Video)", "ErikaVEVO"), ("Erika".into(), "I Don't Know".into()));
        assert_eq!(bg::clean("Wish (feat. Trippie Redd)", "Diplo"), ("Diplo".into(), "Wish".into()));
        assert_eq!(bg::clean("Track - Remix", "Artist"), ("Artist".into(), "Track - Remix".into()));
    }
    #[test]
    fn bar_color() {
        // a white strip with some dark text and a red button
        let mut px = [250u8, 251, 252, 255].repeat(700);
        px.extend([20u8, 20, 20, 255].repeat(200));
        px.extend([0u8, 0, 255, 255].repeat(100));
        let c = sys::main_color(&px);
        assert!((c[0] * 255.0 - 252.0).abs() < 0.5 && (c[2] * 255.0 - 250.0).abs() < 0.5, "{c:?}");
    }
    #[test]
    fn search_order() {
        assert!(score("Firefox", "fire") < score("Mozilla Firefox", "fire"));
        assert!(score("Mozilla Firefox", "fire") < score("Wildfire", "fire"));
        assert_eq!(score("Steam", "fire"), None);
    }
}
