//! Everything asked from Windows: open windows, the taskbar, icons, radios, brightness, theme, autostart.
use crate::glass::{Back, Img};
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

// ───────────── windows

#[derive(Clone)]
pub struct Task {
    pub hwnd: isize,
    /// exe path, or shell:AppsFolder\… for store apps
    pub key: String,
    pub title: String,
}

pub fn exe_of(h: HWND) -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        if ok.is_ok() { String::from_utf16_lossy(&b[..n as usize]) } else { String::new() }
    }
}

pub fn key_of(h: HWND) -> String {
    let exe = exe_of(h);
    if exe.to_lowercase().ends_with("applicationframehost.exe") {
        let id = unsafe {
            SHGetPropertyStoreForWindow::<IPropertyStore>(h)
                .and_then(|s| s.GetValue(&windows::Win32::Foundation::PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 }))
                .map(|v| v.to_string())
                .unwrap_or_default()
        };
        if !id.is_empty() {
            return format!("shell:AppsFolder\\{id}");
        }
    }
    exe
}

pub fn title_of(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

/// The windows that belong in a dock: the same rules as the taskbar's.
pub fn tasks() -> Vec<Task> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut Vec<Task>);
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let owned = GetWindow(h, GW_OWNER).map(|o| !o.is_invalid()).unwrap_or(false);
        if !IsWindowVisible(h).as_bool() || ex & WS_EX_TOOLWINDOW.0 != 0 || ex & WS_EX_NOACTIVATE.0 != 0 || (owned && ex & WS_EX_APPWINDOW.0 == 0) {
            return true.into();
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        let title = title_of(h);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if cloaked != 0 || title.is_empty() || pid == GetCurrentProcessId() {
            return true.into();
        }
        let key = key_of(h);
        if !key.is_empty() {
            out.push(Task { hwnd: h.0 as isize, key, title });
        }
        true.into()
    }
    let mut v: Vec<Task> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

pub fn hw(h: isize) -> HWND {
    HWND(h as _)
}
pub fn activate(h: isize) {
    unsafe {
        if IsIconic(hw(h)).as_bool() {
            let _ = ShowWindowAsync(hw(h), SW_RESTORE);
        }
        let _ = SetForegroundWindow(hw(h));
    }
}
pub fn show(h: isize, c: SHOW_WINDOW_CMD) {
    unsafe {
        let _ = ShowWindowAsync(hw(h), c);
    }
}
pub fn close(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hw(h)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
    }
}
/// Places a window into a part of the working area: x, y, w, h as fractions.
pub fn tile(h: isize, x: f32, y: f32, w: f32, hh: f32) {
    unsafe {
        let mut a = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut a as *mut _ as _), Default::default());
        let _ = ShowWindow(hw(h), SW_RESTORE);
        // the invisible resize border is outside of what is seen
        let (mut o, mut i) = (RECT::default(), RECT::default());
        let _ = GetWindowRect(hw(h), &mut o);
        let _ = DwmGetWindowAttribute(hw(h), DWMWA_EXTENDED_FRAME_BOUNDS, &mut i as *mut _ as _, 16);
        let (l, t, r, b) = (i.left - o.left, i.top - o.top, o.right - i.right, o.bottom - i.bottom);
        let (aw, ah) = ((a.right - a.left) as f32, (a.bottom - a.top) as f32);
        let _ = SetWindowPos(
            hw(h), None, a.left + (aw * x) as i32 - l, a.top + (ah * y) as i32 - t, (aw * w) as i32 + l + r, (ah * hh) as i32 + t + b,
            SWP_NOZORDER | SWP_ASYNCWINDOWPOS,
        );
    }
}
pub fn is_desktop(h: HWND) -> bool {
    let mut c = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut c) };
    matches!(String::from_utf16_lossy(&c[..n.max(0) as usize]).as_str(), "WorkerW" | "Progman")
}
/// A foreign window covers the whole main monitor (a game, a video, a presentation).
pub fn fullscreen(sw: i32, sh: i32) -> bool {
    unsafe {
        let f = GetForegroundWindow();
        if f.is_invalid() || f == GetShellWindow() || f == GetDesktopWindow() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(f, Some(&mut pid));
        let mut c = [0u16; 64];
        let n = GetClassNameW(f, &mut c);
        let class = String::from_utf16_lossy(&c[..n.max(0) as usize]);
        if pid == GetCurrentProcessId() || matches!(class.as_str(), "WorkerW" | "Progman" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow" | "MultitaskingViewFrame" | "ForegroundStaging") {
            return false;
        }
        let mut q = RECT::default();
        let _ = GetWindowRect(f, &mut q);
        // Islet's region picker covers the screen too, but it is not a game
        if exe_of(f).to_lowercase().ends_with("\\islet.exe") {
            return false;
        }
        q.left <= 0 && q.top <= 0 && q.right >= sw && q.bottom >= sh && !IsZoomed(f).as_bool()
            || (q.left == 0 && q.top == 0 && q.right == sw && q.bottom == sh)
    }
}

/// The front maximised window of the main monitor, 0 when there is none.
pub fn maximised(sw: i32) -> isize {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut (i32, isize));
        if !IsWindowVisible(h).as_bool() || !IsZoomed(h).as_bool() || IsIconic(h).as_bool() || GetWindowTextLengthW(h) == 0 {
            return true.into();
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        let mut q = RECT::default();
        let _ = GetWindowRect(h, &mut q);
        let mid = (q.left + q.right) / 2;
        if cloaked != 0 || mid < 0 || mid >= out.0 || q.top > 60 || q.bottom < 0 {
            return true.into();
        }
        out.1 = h.0 as isize;
        false.into()
    }
    let mut v = (sw, 0isize);
    unsafe {
        // stopping early is reported as an error
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v.1
}
/// Something else covers the whole screen (Islet's region picker): what is seen is not the window's colour.
pub fn covered(sw: i32, sh: i32, by_other_than: isize) -> bool {
    unsafe {
        let f = GetForegroundWindow();
        let mut q = RECT::default();
        let _ = GetWindowRect(f, &mut q);
        f.0 as isize != by_other_than && !is_desktop(f) && q.left <= 0 && q.top <= 0 && q.right >= sw && q.bottom >= sh
    }
}
/// The main colour of a thin strip of the screen: the most frequent one, so tabs, buttons and text do not count.
pub fn strip_color(y: i32, sw: i32) -> Option<[f32; 3]> {
    unsafe {
        let s = GetDC(None);
        let d = CreateCompatibleDC(Some(s));
        let b = CreateCompatibleBitmap(s, sw, 2);
        let old = SelectObject(d, b.into());
        let ok = BitBlt(d, 0, 0, sw, 2, Some(s), 0, y, SRCCOPY).is_ok();
        SelectObject(d, old);
        let i = from_hbitmap(b);
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(d);
        ReleaseDC(None, s);
        i.filter(|_| ok).map(|i| main_color(&i.px))
    }
}
pub fn main_color(px: &[u8]) -> [f32; 3] {
    let mut bins = std::collections::HashMap::<u16, [u32; 4]>::new();
    for p in px.chunks_exact(4) {
        let e = bins.entry((p[2] as u16 >> 4) << 8 | (p[1] as u16 >> 4) << 4 | p[0] as u16 >> 4).or_default();
        for (k, v) in [p[2] as u32, p[1] as u32, p[0] as u32, 1].into_iter().enumerate() {
            e[k] += v;
        }
    }
    let m = bins.into_values().max_by_key(|e| e[3]).unwrap_or([0, 0, 0, 1]);
    let n = m[3] as f32 * 255.0;
    [m[0] as f32 / n, m[1] as f32 / n, m[2] as f32 / n]
}

/// Makes room for Islet, the "dynamic island" at the top of the screen. It places itself under the strip
/// reserved for our bar; its home is the very edge, over the empty middle of the bar. Islet takes a move from
/// outside as its new place and does not save it. An island the user put elsewhere is left alone.
pub fn yield_to_island(bar: HWND, px: i32, sw: i32) {
    unsafe {
        let Ok(h) = FindWindowW(w!("Tauri Window"), w!("Islet")) else { return };
        if !IsWindowVisible(h).as_bool() || !exe_of(h).to_lowercase().ends_with("\\islet.exe") {
            return;
        }
        let f = SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        let mut q = RECT::default();
        let _ = GetWindowRect(h, &mut q);
        let dragging = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0;
        if q.top == px && q.left < sw && q.right > 0 && !dragging {
            let _ = SetWindowPos(h, None, q.left, 0, 0, 0, f | SWP_NOZORDER);
        }
        // the bar goes right below the island when it is found above it
        let mut up = GetWindow(h, GW_HWNDPREV);
        while let Ok(o) = up {
            if o == bar {
                let _ = SetWindowPos(bar, Some(h), 0, 0, 0, 0, f | SWP_NOMOVE);
                break;
            }
            up = GetWindow(o, GW_HWNDPREV);
        }
    }
}

// ───────────── taskbar

fn tray() -> HWND {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default() }
}
fn tray_state(set: Option<u32>) -> u32 {
    unsafe {
        let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: tray(), ..Default::default() };
        match set {
            Some(s) => {
                d.lParam = LPARAM(s as isize);
                SHAppBarMessage(ABM_SETSTATE, &mut d) as u32
            }
            None => SHAppBarMessage(ABM_GETSTATE, &mut d) as u32,
        }
    }
}
fn state_file() -> PathBuf {
    crate::conf::dir().join("taskbar.state")
}
pub fn taskbar_visible() -> bool {
    unsafe { IsWindowVisible(tray()).as_bool() }
}
/// Hides the Windows taskbar. How it was is written to a file first, so it can always be put back.
pub fn taskbar_hide() {
    if tray().is_invalid() {
        return;
    }
    if !state_file().exists() {
        let _ = std::fs::write(state_file(), tray_state(None).to_string());
    }
    if tray_state(None) & ABS_AUTOHIDE == 0 {
        tray_state(Some(ABS_AUTOHIDE));
    }
    unsafe {
        let _ = ShowWindow(tray(), SW_HIDE);
    }
}
pub fn taskbar_peek() {
    unsafe {
        let _ = ShowWindow(tray(), SW_SHOWNOACTIVATE);
        let _ = SetForegroundWindow(tray());
    }
}
pub fn taskbar_restore() {
    if let Ok(s) = std::fs::read_to_string(state_file()) {
        tray_state(Some(s.trim().parse().unwrap_or(0)));
        taskbar_show();
        let _ = std::fs::remove_file(state_file());
    }
}
/// Explorer works on the changes above a little later and may hide the taskbar again, so this makes sure
/// it stays visible.
pub fn taskbar_show() {
    let mut good = 0;
    for _ in 0..30 {
        if taskbar_visible() {
            good += 1;
            if good == 4 {
                return;
            }
        } else {
            good = 0;
            unsafe {
                let _ = ShowWindow(tray(), SW_SHOWNOACTIVATE);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
}

/// Reserves a strip of the screen, so maximised windows do not go under the bar or the dock.
pub fn reserve(h: HWND, top: bool, px: i32, sw: i32, sh: i32, register: bool) {
    unsafe {
        let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, uCallbackMessage: WM_APP + 9, ..Default::default() };
        if register {
            SHAppBarMessage(ABM_NEW, &mut d);
        }
        d.uEdge = if top { ABE_TOP } else { ABE_BOTTOM };
        d.rc = if top { RECT { left: 0, top: 0, right: sw, bottom: px } } else { RECT { left: 0, top: sh - px, right: sw, bottom: sh } };
        SHAppBarMessage(ABM_SETPOS, &mut d);
    }
}
pub fn unreserve(h: HWND) {
    unsafe {
        let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() };
        SHAppBarMessage(ABM_REMOVE, &mut d);
    }
}

// ───────────── pictures

pub fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
fn wic_img(f: &IWICImagingFactory, dec: IWICBitmapDecoder, max: u32) -> Result<Img> {
    unsafe {
        let fr = dec.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        fr.GetSize(&mut w, &mut h)?;
        let k = (max as f32 / w.max(h) as f32).min(1.0);
        let (nw, nh) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
        let sc = f.CreateBitmapScaler()?;
        sc.Initialize(&fr, nw, nh, WICBitmapInterpolationModeFant)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&sc, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u8; (nw * nh * 4) as usize];
        c.CopyPixels(std::ptr::null(), nw * 4, &mut px)?;
        Ok(Img { w: nw as usize, h: nh as usize, px })
    }
}
pub fn load(path: &str, max: u32) -> Option<Img> {
    let f = wic().ok()?;
    let p = wide(path);
    let d = unsafe { f.CreateDecoderFromFilename(PCWSTR(p.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()? };
    wic_img(&f, d, max).ok()
}
pub fn decode(b: &[u8], max: u32) -> Option<Img> {
    let f = wic().ok()?;
    unsafe {
        let s = f.CreateStream().ok()?;
        s.InitializeFromMemory(b).ok()?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        wic_img(&f, d, max).ok()
    }
}

fn from_hbitmap(b: HBITMAP) -> Option<Img> {
    unsafe {
        let mut m = BITMAP::default();
        GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _));
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (n > 0).then_some(Img { w: w as usize, h: h as usize, px })
    }
}

/// The icon of a file, a program or a shell:AppsFolder item.
pub fn icon(key: &str, size: i32) -> Option<Img> {
    unsafe {
        let p = wide(key);
        let it: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(p.as_ptr()), None).ok()?;
        let b = it.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let i = from_hbitmap(b);
        let _ = DeleteObject(b.into());
        let mut i = i?;
        // very old icons carry no transparency at all
        if i.px.chunks_exact(4).all(|p| p[3] == 0) {
            i.px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        }
        // and some come with colours that were not multiplied by the transparency
        if i.px.chunks_exact(4).any(|p| p[0] > p[3] || p[1] > p[3] || p[2] > p[3]) {
            for p in i.px.chunks_exact_mut(4) {
                for c in 0..3 {
                    p[c] = (p[c] as u32 * p[3] as u32 / 255) as u8;
                }
            }
        }
        Some(i)
    }
}

/// A shrunk copy of a part of the screen, taken once when a panel opens.
pub fn grab(x: i32, y: i32, w: i32, h: i32) -> Option<Back> {
    unsafe {
        let (dw, dh) = ((w / 2).max(2), (h / 2).max(2));
        let s = GetDC(None);
        let d = CreateCompatibleDC(Some(s));
        let b = CreateCompatibleBitmap(s, dw, dh);
        let old = SelectObject(d, b.into());
        SetStretchBltMode(d, HALFTONE);
        let ok = StretchBlt(d, 0, 0, dw, dh, Some(s), x, y, w, h, SRCCOPY).as_bool();
        SelectObject(d, old);
        let i = from_hbitmap(b);
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(d);
        ReleaseDC(None, s);
        let mut img = i.filter(|_| ok)?;
        img.px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        img.blur(2);
        Some(Back { img, ox: x as f32, oy: y as f32, scale: 0.5 })
    }
}

pub fn wallpaper() -> String {
    let mut b = [0u16; 1024];
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr() as _), Default::default());
    }
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)])
}
pub fn set_wallpaper(p: &str) {
    let mut v = wide(p);
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(v.as_mut_ptr() as _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
    }
}

// ───────────── launching

pub fn open(what: &str) {
    open_args(what, "")
}
pub fn open_args(what: &str, args: &str) {
    let (f, a) = (wide(what), wide(args));
    let dir = Path::new(what).parent().map(|p| p.to_string_lossy().to_string()).filter(|_| what.contains(":\\")).unwrap_or_default();
    let d = wide(&dir);
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(f.as_ptr()), if args.is_empty() { PCWSTR::null() } else { PCWSTR(a.as_ptr()) }, if dir.is_empty() { PCWSTR::null() } else { PCWSTR(d.as_ptr()) }, SW_SHOWNORMAL);
    }
}

/// Every program of the Start menu: (name, shell:AppsFolder\id).
pub fn apps() -> Vec<(String, String)> {
    let mut v = vec![];
    unsafe {
        let Ok(f) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return v };
        let Ok(e) = f.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return v };
        loop {
            let mut it = [None];
            let mut n = 0;
            if e.Next(&mut it, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(i) = it[0].take() else { break };
            let s = |k| {
                i.GetDisplayName(k)
                    .map(|p| {
                        let s = p.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(p.0 as _));
                        s
                    })
                    .unwrap_or_default()
            };
            let (name, id) = (s(SIGDN_NORMALDISPLAY), s(SIGDN_PARENTRELATIVEPARSING));
            let low = name.to_lowercase();
            if low.contains("uninstall") || low.starts_with("удалить") || low.starts_with("деинсталл") || low.starts_with("видалити") {
                continue;
            }
            if !name.is_empty() && !id.is_empty() {
                v.push((name, format!("shell:AppsFolder\\{id}")));
            }
        }
    }
    v.sort_by_key(|a| a.0.to_lowercase());
    v
}

/// What is pinned to the Windows taskbar: the first contents of the dock.
pub fn taskbar_pins() -> Vec<String> {
    let dir = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut v: Vec<String> = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let t = lnk(&e.path());
        if t.to_lowercase().ends_with(".exe") && Path::new(&t).exists() && !t.to_lowercase().ends_with("\\explorer.exe") && !v.contains(&t) {
            v.push(t);
        }
    }
    v
}
fn lnk(p: &Path) -> String {
    unsafe {
        (|| -> Result<String> {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let f: IPersistFile = l.cast()?;
            let w = wide(&p.to_string_lossy());
            f.Load(PCWSTR(w.as_ptr()), STGM_READ)?;
            let mut b = [0u16; 1024];
            l.GetPath(&mut b, std::ptr::null_mut(), 0)?;
            Ok(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]))
        })()
        .unwrap_or_default()
    }
}

/// A readable name: the description inside the exe, or the file name.
pub fn app_name(key: &str) -> String {
    use windows::Win32::Storage::FileSystem::*;
    if key.starts_with("shell:") {
        let p = wide(key);
        return unsafe {
            SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(p.as_ptr()), None)
                .and_then(|i| i.GetDisplayName(SIGDN_NORMALDISPLAY))
                .map(|s| {
                    let r = s.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(s.0 as _));
                    r
                })
                .unwrap_or_default()
        };
    }
    let stem = Path::new(key).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if stem.eq_ignore_ascii_case("explorer") {
        return "Проводник".into();
    }
    let p = wide(key);
    unsafe {
        let n = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
        if n > 0 {
            let mut b = vec![0u8; n as usize];
            if GetFileVersionInfoW(PCWSTR(p.as_ptr()), None, n, b.as_mut_ptr() as _).is_ok() {
                let (mut q, mut l) = (std::ptr::null_mut(), 0);
                if VerQueryValueW(b.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut q, &mut l).as_bool() && l >= 4 {
                    let t = *(q as *const [u16; 2]);
                    let k = wide(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]));
                    if VerQueryValueW(b.as_ptr() as _, PCWSTR(k.as_ptr()), &mut q, &mut l).as_bool() && l > 1 {
                        let s = String::from_utf16_lossy(std::slice::from_raw_parts(q as *const u16, l as usize));
                        let s = s.trim_matches('\0').trim().to_string();
                        if !s.is_empty() && s.chars().count() < 40 {
                            return s;
                        }
                    }
                }
            }
        }
    }
    let mut c = stem.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

// ───────────── switches

fn reg_get(path: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, path, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).is_ok().then_some(v) }
}
const PERS: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
pub fn dark_mode() -> bool {
    reg_get(PERS, w!("AppsUseLightTheme")) == Some(0)
}
pub fn set_dark(on: bool) {
    let v = (!on) as u32;
    unsafe {
        for n in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PERS, n, REG_DWORD.0, Some(&v as *const _ as _), 4);
        }
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").0 as isize));
    }
}
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("MacShell"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}
pub fn set_autostart(on: bool) {
    unsafe {
        if on {
            let v = wide(&format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()));
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("MacShell"), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("MacShell"));
        }
    }
}

/// (has battery, percent, charging)
pub fn battery() -> Option<(u8, bool)> {
    use windows::Win32::System::Power::*;
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some((s.BatteryLifePercent, s.ACLineStatus == 1))
}
pub fn keep_awake(on: bool) {
    use windows::Win32::System::Power::*;
    unsafe {
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
}
pub fn idle_secs() -> u32 {
    unsafe {
        let mut l = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
        let _ = GetLastInputInfo(&mut l);
        windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(l.dwTime) / 1000
    }
}
pub fn keys(k: &[VIRTUAL_KEY]) {
    let mk = |v: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: v, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } },
    };
    let v: Vec<INPUT> = k.iter().map(|v| mk(*v, false)).chain(k.iter().rev().map(|v| mk(*v, true))).collect();
    unsafe {
        SendInput(&v, size_of::<INPUT>() as i32);
    }
}
pub fn layout() -> String {
    unsafe {
        let t = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let id = GetKeyboardLayout(t).0 as usize as u32 & 0xffff;
        match id & 0x3ff {
            0x19 => "RU",
            0x22 => "UA",
            0x23 => "BY",
            0x09 => "EN",
            0x07 => "DE",
            0x0c => "FR",
            0x0a => "ES",
            0x15 => "PL",
            0x10 => "IT",
            0x16 => "PT",
            0x1f => "TR",
            0x3f => "KZ",
            0x04 => "ZH",
            0x11 => "JA",
            0x12 => "KO",
            _ => "⌨",
        }
        .into()
    }
}

// ───────────── slow things, called from background threads

/// Brightness 0..1 of the main monitor: a laptop panel, or DDC/CI of an external monitor.
pub fn brightness(set: Option<f32>) -> Option<f32> {
    lcd(set).or_else(|| ddc(set))
}
fn lcd(set: Option<f32>) -> Option<f32> {
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::IO::DeviceIoControl;
    const QUERY: u32 = 0x23_0498;
    const SET: u32 = 0x23_049C;
    unsafe {
        let h = CreateFileW(w!(r"\\.\LCD"), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let r = (|| {
            let (mut b, mut n) = ([0u8; 3], 0u32);
            DeviceIoControl(h, QUERY, None, 0, Some(b.as_mut_ptr() as _), 3, Some(&mut n), None).ok()?;
            if let Some(v) = set {
                let p = (v * 100.0) as u8;
                let q = [3u8, p, p];
                DeviceIoControl(h, SET, Some(q.as_ptr() as _), 3, None, 0, Some(&mut n), None).ok()?;
                return Some(v);
            }
            Some(b[1] as f32 / 100.0)
        })();
        let _ = CloseHandle(h);
        r
    }
}
fn ddc(set: Option<f32>) -> Option<f32> {
    use windows::Win32::Devices::Display::*;
    unsafe {
        let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut p = [PHYSICAL_MONITOR::default()];
        GetPhysicalMonitorsFromHMONITOR(m, &mut p).ok()?;
        let h = p[0].hPhysicalMonitor;
        let (mut a, mut c, mut b) = (0, 0, 0);
        let ok = GetMonitorBrightness(h, &mut a, &mut c, &mut b) != 0 && b > a;
        let mut v = ok.then(|| (c - a) as f32 / (b - a) as f32);
        if let (true, Some(s)) = (ok, set) {
            SetMonitorBrightness(h, a + (s * (b - a) as f32).round() as u32);
            v = Some(s);
        }
        let _ = DestroyPhysicalMonitors(&p);
        v
    }
}

#[derive(Clone, Default)]
pub struct Net {
    pub name: String,
    pub wifi: bool,
    /// None: no such radio in this computer
    pub wifi_on: Option<bool>,
    pub bt_on: Option<bool>,
}
pub fn net() -> Net {
    use windows::Devices::Radios::*;
    use windows::Networking::Connectivity::NetworkInformation;
    let mut n = Net::default();
    if let Ok(p) = NetworkInformation::GetInternetConnectionProfile() {
        n.name = p.ProfileName().map(|h| h.to_string()).unwrap_or_default();
        n.wifi = p.IsWlanConnectionProfile().unwrap_or(false);
    }
    if let Ok(l) = Radio::GetRadiosAsync().and_then(|o| o.join()) {
        for r in l {
            let on = r.State().map(|s| s == RadioState::On).unwrap_or(false);
            match r.Kind() {
                Ok(RadioKind::WiFi) => n.wifi_on = Some(on),
                Ok(RadioKind::Bluetooth) => n.bt_on = Some(on),
                _ => {}
            }
        }
    }
    n
}
pub fn radio(bt: bool, on: bool) {
    use windows::Devices::Radios::*;
    let _ = Radio::RequestAccessAsync().and_then(|o| o.join());
    if let Ok(l) = Radio::GetRadiosAsync().and_then(|o| o.join()) {
        for r in l {
            if r.Kind().ok() == Some(if bt { RadioKind::Bluetooth } else { RadioKind::WiFi }) {
                let _ = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|o| o.join());
            }
        }
    }
}

/// Files of the user's own folders, for Spotlight.
pub fn files() -> Vec<String> {
    let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let mut out = vec![];
    let mut todo: Vec<(PathBuf, u32)> = ["Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos"].iter().rev().map(|d| (home.join(d), 0)).collect();
    while let Some((d, depth)) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let Ok(t) = e.file_type() else { continue };
            if n.starts_with('.') || n == "desktop.ini" || n == "node_modules" || n == "target" {
                continue;
            }
            if t.is_dir() && depth < 5 {
                todo.push((e.path(), depth + 1));
            }
            out.push(e.path().to_string_lossy().to_string());
            if out.len() >= 40_000 {
                return out;
            }
        }
    }
    out
}
