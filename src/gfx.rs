//! Direct2D drawing into DirectComposition surfaces. Opening and closing panels is animated by the Windows
//! compositor itself, so the program draws a panel once, not once per frame.
use crate::glass::{lens, Back, Img, Look};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows_numerics::{Matrix3x2, Vector2};

pub type Rgba = [f32; 4];
pub const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];
pub const BLACK: Rgba = [0.0, 0.0, 0.0, 1.0];
pub fn w(a: f32) -> Rgba {
    [1.0, 1.0, 1.0, a]
}
pub fn rgb(v: u32) -> Rgba {
    [(v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0]
}
pub fn alpha(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a]
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn has(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.1 >= self.y && p.0 < self.x + self.w && p.1 < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> R {
        r(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    fn f(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Ui,
    Icon,
    Round,
    Serif,
    Cond,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Al {
    L,
    C,
    R,
}

pub struct Gfx {
    pub dc: ID2D1DeviceContext,
    dxgi: IDXGIFactory2,
    d3d: ID3D11Device,
    comp: IDCompositionDevice,
    dw: IDWriteFactory5,
    fonts: IDWriteFontCollection1,
    brush: ID2D1SolidColorBrush,
    formats: RefCell<HashMap<(Font, u32, i32, Al, bool), IDWriteTextFormat>>,
    pub scale: f32,
    pub software: bool,
}

impl Gfx {
    pub fn new(scale: f32) -> Result<Gfx> {
        unsafe {
            let mut d3d = None;
            let mut software = false;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
            for t in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                if D3D11CreateDevice(None, t, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).is_ok() {
                    software = t == D3D_DRIVER_TYPE_WARP;
                    break;
                }
            }
            let d3d = d3d.ok_or(Error::from(E_FAIL))?;
            let dx: IDXGIDevice1 = d3d.cast()?;
            let _ = dx.SetMaximumFrameLatency(1);
            let dxgi: IDXGIFactory2 = dx.GetAdapter()?.GetParent()?;
            let d2d = D2D1CreateDevice(&dx, None)?;
            let dc = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetDpi(96.0 * scale, 96.0 * scale);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let comp: IDCompositionDevice = DCompositionCreateDevice(&dx)?;
            let dw: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            static RUNDE: &[u8] = include_bytes!("../assets/OpenRunde-Semibold.otf");
            let ld = dw.CreateInMemoryFontFileLoader()?;
            dw.RegisterFontFileLoader(&ld)?;
            let file = ld.CreateInMemoryFontFileReference(&dw, RUNDE.as_ptr() as _, RUNDE.len() as u32, None)?;
            let b = dw.CreateFontSetBuilder()?;
            b.AddFontFile(&file)?;
            let fonts = dw.CreateFontCollectionFromFontSet(&b.CreateFontSet()?)?;
            Ok(Gfx { dc, dxgi, d3d, comp, dw, fonts, brush, formats: Default::default(), scale, software })
        }
    }

    fn format(&self, font: Font, size: f32, weight: i32, al: Al, wrap: bool) -> IDWriteTextFormat {
        let key = (font, (size * 8.0) as u32, weight, al, wrap);
        if let Some(f) = self.formats.borrow().get(&key) {
            return f.clone();
        }
        unsafe {
            let (name, coll) = match font {
                Font::Ui => (w!("Segoe UI"), None),
                Font::Icon => (w!("Segoe MDL2 Assets"), None),
                Font::Round => (w!("Open Runde"), Some(&self.fonts)),
                Font::Serif => (w!("Georgia"), None),
                Font::Cond => (w!("Bahnschrift"), None),
            };
            let stretch = if font == Font::Cond { DWRITE_FONT_STRETCH_CONDENSED } else { DWRITE_FONT_STRETCH_NORMAL };
            let coll: Option<IDWriteFontCollection> = coll.and_then(|c| c.cast().ok());
            let f = self
                .dw
                .CreateTextFormat(name, coll.as_ref(), DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, stretch, size, w!("ru-RU"))
                .expect("text format");
            let _ = f.SetTextAlignment(match al {
                Al::L => DWRITE_TEXT_ALIGNMENT_LEADING,
                Al::C => DWRITE_TEXT_ALIGNMENT_CENTER,
                Al::R => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = f.SetParagraphAlignment(if wrap { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER });
            let _ = f.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            if font != Font::Icon {
                if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&f) {
                    let t = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                    let _ = f.SetTrimming(&t, &sign);
                }
            }
            self.formats.borrow_mut().insert(key, f.clone());
            f
        }
    }

    pub fn measure(&self, s: &str, font: Font, size: f32, weight: i32) -> f32 {
        let f = self.format(font, size, weight, Al::L, false);
        let u: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            if let Ok(l) = self.dw.CreateTextLayout(&u, &f, 4000.0, 100.0) {
                let _ = l.GetMetrics(&mut m);
            }
            m.widthIncludingTrailingWhitespace
        }
    }

    pub fn bitmap(&self, i: &Img) -> Option<ID2D1Bitmap1> {
        if i.w == 0 || i.h == 0 || i.px.len() < i.w * i.h * 4 {
            return None;
        }
        let p = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width: i.w as u32, height: i.h as u32 }, Some(i.px.as_ptr() as _), i.w as u32 * 4, &p).ok() }
    }

    fn ramp(&self, a: f32, b: f32, t: f32) -> Option<IDCompositionAnimation> {
        unsafe {
            let n = self.comp.CreateAnimation().ok()?;
            let d = b - a;
            n.AddCubic(0.0, a, 3.0 * d / t, -3.0 * d / (t * t), d / (t * t * t)).ok()?;
            n.End(t as f64, b).ok()?;
            Some(n)
        }
    }
}

type GKey = [i32; 12];

/// The drawing surface of one window.
pub struct Surface {
    swap: IDXGISwapChain1,
    target: ID2D1Bitmap1,
    _ct: IDCompositionTarget,
    visual: IDCompositionVisual,
    glass: RefCell<HashMap<GKey, ID2D1Bitmap1>>,
    pub w: f32,
    pub h: f32,
}

impl Surface {
    pub fn new(g: &Gfx, hwnd: HWND, pw: i32, ph: i32) -> Result<Surface> {
        unsafe {
            let d = DXGI_SWAP_CHAIN_DESC1 {
                Width: pw.max(1) as u32,
                Height: ph.max(1) as u32,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = g.dxgi.CreateSwapChainForComposition(&g.d3d, &d, None)?;
            let buf: IDXGISurface = swap.GetBuffer(0)?;
            let p = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0 * g.scale,
                dpiY: 96.0 * g.scale,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let target = g.dc.CreateBitmapFromDxgiSurface(&buf, Some(&p))?;
            let ct = g.comp.CreateTargetForHwnd(hwnd, true)?;
            let visual = g.comp.CreateVisual()?;
            visual.SetContent(&swap)?;
            ct.SetRoot(&visual)?;
            g.comp.Commit()?;
            Ok(Surface { swap, target, _ct: ct, visual, glass: Default::default(), w: pw as f32 / g.scale, h: ph as f32 / g.scale })
        }
    }

    /// Fade and zoom in or out, run by the compositor. (cx, cy) in DIP is the point it grows from.
    pub fn animate(&self, g: &Gfx, open: bool, cx: f32, cy: f32, from: f32, secs: f32) {
        unsafe {
            let (a, b) = if open { (0.0, 1.0) } else { (1.0, 0.0) };
            let (sa, sb) = if open { (from, 1.0) } else { (1.0, from) };
            let _ = (|| -> Result<()> {
                let e = g.comp.CreateEffectGroup()?;
                let s = g.comp.CreateScaleTransform()?;
                s.SetCenterX2(cx * g.scale)?;
                s.SetCenterY2(cy * g.scale)?;
                if let (Some(o), Some(z)) = (g.ramp(a, b, secs), g.ramp(sa, sb, secs)) {
                    e.SetOpacity(&o)?;
                    s.SetScaleX(&z)?;
                    s.SetScaleY(&z)?;
                }
                self.visual.SetEffect(&e)?;
                self.visual.SetTransform(&s)?;
                g.comp.Commit()
            })();
        }
    }

    pub fn forget_glass(&self) {
        self.glass.borrow_mut().clear();
    }
}

/// Draws one frame of a window and notes what can be clicked. All sizes are in DIP.
pub struct Canvas<'a, A> {
    pub g: &'a Gfx,
    s: &'a Surface,
    pub back: Rc<Back>,
    pub soft: Option<ID2D1Bitmap1>,
    /// the window's corner on the screen, pixels
    pub org: (f32, f32),
    pub mouse: (f32, f32),
    pub hits: Vec<(R, A)>,
    pub w: f32,
    pub h: f32,
    pub tint: f32,
    /// `back` is the album cover now, so its glass is kept apart from the wallpaper's
    pub over_art: bool,
}

pub fn mat(sx: f32, sy: f32, dx: f32, dy: f32) -> Matrix3x2 {
    Matrix3x2 { M11: sx, M12: 0.0, M21: 0.0, M22: sy, M31: dx, M32: dy }
}

impl<'a, A> Canvas<'a, A> {
    pub fn begin(g: &'a Gfx, s: &'a Surface, back: Rc<Back>, soft: Option<ID2D1Bitmap1>, org: (f32, f32), mouse: (f32, f32), tint: f32) -> Self {
        unsafe {
            g.dc.SetTarget(&s.target);
            g.dc.BeginDraw();
            g.dc.SetTransform(&mat(1.0, 1.0, 0.0, 0.0));
            g.dc.Clear(Some(&D2D1_COLOR_F::default()));
        }
        Canvas { g, s, back, soft, org, mouse, hits: vec![], w: s.w, h: s.h, tint, over_art: false }
    }

    /// Returns the click areas, or an error when the video device was lost.
    pub fn end(self) -> Result<Vec<(R, A)>> {
        unsafe {
            let e = self.g.dc.EndDraw(None, None);
            self.g.dc.SetTarget(None);
            e?;
            self.s.swap.Present(0, DXGI_PRESENT(0)).ok()?;
        }
        Ok(self.hits)
    }

    fn br(&self, c: Rgba) -> &ID2D1SolidColorBrush {
        unsafe { self.g.brush.SetColor(&D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] }) };
        &self.g.brush
    }
    pub fn hit(&mut self, q: R, a: A) {
        self.hits.push((q, a));
    }
    pub fn over(&self, q: R) -> bool {
        q.has(self.mouse)
    }

    pub fn fill(&self, q: R, rad: f32, c: Rgba) {
        let rad = rad.min(q.w / 2.0).min(q.h / 2.0).max(0.0);
        unsafe {
            if rad < 0.1 {
                self.g.dc.FillRectangle(&q.f(), self.br(c))
            } else {
                self.g.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.f(), radiusX: rad, radiusY: rad }, self.br(c))
            }
        }
    }
    pub fn stroke(&self, q: R, rad: f32, c: Rgba, t: f32) {
        unsafe { self.g.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.f(), radiusX: rad, radiusY: rad }, self.br(c), t, None) }
    }
    pub fn dot(&self, x: f32, y: f32, rad: f32, c: Rgba) {
        unsafe { self.g.dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: rad, radiusY: rad }, self.br(c)) }
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), c: Rgba, t: f32) {
        unsafe { self.g.dc.DrawLine(Vector2 { X: a.0, Y: a.1 }, Vector2 { X: b.0, Y: b.1 }, self.br(c), t, None) }
    }
    pub fn poly(&self, pts: &[(f32, f32)], c: Rgba) {
        unsafe {
            let _ = (|| -> Result<()> {
                let f = self.g.dc.GetFactory()?;
                let p = f.CreatePathGeometry()?;
                let s = p.Open()?;
                s.BeginFigure(Vector2 { X: pts[0].0, Y: pts[0].1 }, D2D1_FIGURE_BEGIN_FILLED);
                for q in &pts[1..] {
                    s.AddLine(Vector2 { X: q.0, Y: q.1 });
                }
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
                s.Close()?;
                self.g.dc.FillGeometry(&p, self.br(c), None);
                // rounds the corners off a little, like the Apple symbols
                self.g.dc.DrawGeometry(&p, self.br(c), 1.2, None);
                Ok(())
            })();
        }
    }

    pub fn text_in(&self, s: &str, q: R, font: Font, size: f32, weight: i32, c: Rgba, al: Al, wrap: bool) {
        if s.is_empty() || c[3] < 0.004 {
            return;
        }
        let f = self.g.format(font, size, weight, al, wrap);
        let u: Vec<u16> = s.encode_utf16().collect();
        unsafe { self.g.dc.DrawText(&u, &f, &q.f(), self.br(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL) }
    }
    pub fn text(&self, s: &str, q: R, size: f32, weight: i32, c: Rgba, al: Al) {
        self.text_in(s, q, Font::Ui, size, weight, c, al, false)
    }
    pub fn icon(&self, ch: char, cx: f32, cy: f32, size: f32, c: Rgba) {
        self.text_in(&ch.to_string(), r(cx - size, cy - size, size * 2.0, size * 2.0), Font::Icon, size, 400, c, Al::C, false)
    }

    /// Everything drawn until `pop` is cut to the rectangle.
    pub fn clip(&self, q: R) {
        unsafe { self.g.dc.PushAxisAlignedClip(&q.f(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }
    pub fn pop(&self) {
        unsafe { self.g.dc.PopAxisAlignedClip() }
    }

    pub fn image(&self, b: &ID2D1Bitmap1, q: R, op: f32) {
        unsafe { self.g.dc.DrawBitmap(b, Some(&q.f()), op, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) }
    }
    /// A picture filling a rounded rectangle (cropped around the middle).
    pub fn picture(&self, b: &ID2D1Bitmap1, q: R, rad: f32, op: f32) {
        unsafe {
            let z = b.GetSize();
            let k = (q.w / z.width).max(q.h / z.height);
            self.bmp_fill(b, q, rad, op, mat(k, k, q.x + (q.w - z.width * k) / 2.0, q.y + (q.h - z.height * k) / 2.0));
        }
    }
    fn bmp_fill(&self, b: &ID2D1Bitmap1, q: R, rad: f32, op: f32, m: Matrix3x2) {
        unsafe {
            let p = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
            };
            let bp = D2D1_BRUSH_PROPERTIES { opacity: op, transform: m };
            if let Ok(br) = self.g.dc.CreateBitmapBrush(b, Some(&p), Some(&bp)) {
                self.g.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.f(), radiusX: rad, radiusY: rad }, &br);
            }
        }
    }

    /// Frosted panel from the blurred wallpaper. Drawn by the video card, for windows that move.
    pub fn frost(&self, q: R, rad: f32, tint: Rgba) {
        if let Some(b) = &self.soft {
            let k = 1.0 / (self.back.scale * self.g.scale) * (self.back.img.w as f32 / unsafe { b.GetSize() }.width);
            let o = ((self.back.ox - self.org.0) / self.g.scale, (self.back.oy - self.org.1) / self.g.scale);
            self.bmp_fill(b, q, rad, 1.0, mat(k, k, o.0, o.1));
        }
        self.fill(q, rad, tint);
        self.stroke(q.inset(0.5), rad, w(0.22), 1.0);
    }

    /// Liquid glass panel. Its picture is computed the first time and kept.
    pub fn glass(&self, q: R, rad: f32, tint: Rgba) {
        let s = self.g.scale;
        let m = 12usize;
        let p = |v: f32| (v * s).round() as i32;
        let key: GKey = [
            p(q.x), p(q.y), p(q.w), p(q.h), p(rad), self.org.0 as i32, self.org.1 as i32,
            (tint[0] * 255.0) as i32, (tint[1] * 255.0) as i32, (tint[2] * 255.0) as i32, (tint[3] * 255.0) as i32,
            self.over_art as i32,
        ];
        let mut c = self.s.glass.borrow_mut();
        if c.len() > 28 {
            c.clear();
        }
        if !c.contains_key(&key) {
            let l = Look { radius: rad * s, tint, bend: 26.0 * s, rim: 1.0, shadow: 0.22 };
            let i = lens(&self.back, self.org.0 + key[0] as f32, self.org.1 + key[1] as f32, key[2].max(2) as usize, key[3].max(2) as usize, m, &l);
            if let Some(b) = self.g.bitmap(&i) {
                c.insert(key, b);
            }
        }
        if let Some(b) = c.get(&key) {
            let q = r((key[0] - m as i32) as f32 / s, (key[1] - m as i32) as f32 / s, (key[2] + 2 * m as i32) as f32 / s, (key[3] + 2 * m as i32) as f32 / s);
            unsafe { self.g.dc.DrawBitmap(b, Some(&q.f()), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) }
        }
    }
    /// The usual dark glass, as strong as chosen in the settings.
    pub fn dark(&self, q: R, rad: f32) {
        self.glass(q, rad, [0.05, 0.06, 0.09, self.tint])
    }

    pub fn slider(&mut self, q: R, v: f32, col: Rgba, knob: bool, a: A) {
        let y = q.cy();
        let v = v.clamp(0.0, 1.0);
        self.fill(r(q.x, y - 2.0, q.w, 4.0), 2.0, w(0.25));
        self.fill(r(q.x, y - 2.0, (q.w * v).max(4.0), 4.0), 2.0, col);
        if knob || self.over(q) {
            self.dot(q.x + q.w * v, y + 0.5, 7.5, [0.0, 0.0, 0.0, 0.25]);
            self.dot(q.x + q.w * v, y, 7.0, WHITE);
        }
        self.hit(q, a);
    }
    pub fn switch(&mut self, x: f32, cy: f32, on: bool, accent: Rgba, a: A) {
        let q = r(x, cy - 10.0, 36.0, 20.0);
        self.fill(q, 10.0, if on { accent } else { w(0.22) });
        self.dot(if on { x + 26.0 } else { x + 10.0 }, cy, 8.0, WHITE);
        self.hit(q, a);
    }

    pub fn play(&self, cx: f32, cy: f32, s: f32, playing: bool, c: Rgba) {
        if playing {
            self.fill(r(cx - s * 0.42, cy - s * 0.5, s * 0.3, s), s * 0.08, c);
            self.fill(r(cx + s * 0.12, cy - s * 0.5, s * 0.3, s), s * 0.08, c);
        } else {
            self.poly(&[(cx - s * 0.36, cy - s * 0.5), (cx + s * 0.5, cy), (cx - s * 0.36, cy + s * 0.5)], c);
        }
    }
    /// The double triangle; `d` is 1 for next and -1 for previous.
    pub fn skip(&self, cx: f32, cy: f32, s: f32, d: f32, c: Rgba) {
        for o in [-0.62, 0.08] {
            let x = cx + d * s * o;
            self.poly(&[(x, cy - s * 0.38), (x + d * s * 0.56, cy), (x, cy + s * 0.38)], c);
        }
    }

    pub fn weather(&self, code: i32, day: bool, cx: f32, cy: f32, s: f32) {
        let sun = rgb(0xffcf33);
        let cloud = |x: f32, y: f32, k: f32, c: Rgba| {
            self.dot(x - 0.24 * k, y + 0.04 * k, 0.18 * k, c);
            self.dot(x, y - 0.08 * k, 0.26 * k, c);
            self.dot(x + 0.25 * k, y + 0.03 * k, 0.19 * k, c);
            self.fill(r(x - 0.26 * k, y, 0.53 * k, 0.22 * k), 0.1 * k, c);
        };
        let orb = |x: f32, y: f32, k: f32| {
            if day {
                self.dot(x, y, 0.24 * k, sun);
                for i in 0..8 {
                    let (b, a) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    self.line((x + a * 0.33 * k, y + b * 0.33 * k), (x + a * 0.44 * k, y + b * 0.44 * k), sun, 0.06 * k);
                }
            } else {
                // a crescent: a disc with a second disc bitten out of its upper right
                let t0 = (-0.12f32).atan2(0.16);
                let arc = |cx: f32, cy: f32, rr: f32, a: f32, b: f32| (0..=20).map(move |i| a + (b - a) * i as f32 / 20.0).map(move |t| (cx + t.cos() * rr * k, cy + t.sin() * rr * k));
                let full = std::f32::consts::TAU;
                let n: Vec<(f32, f32)> = arc(x, y, 0.36, t0 + 0.985, t0 + full - 0.985)
                    .chain(arc(x + 0.16 * k, y - 0.12 * k, 0.30, t0 + full - 1.574, t0 + 1.574))
                    .collect();
                self.poly(&n, rgb(0xf4efd0));
            }
        };
        let grey = rgb(0xdfe5ee);
        match code {
            0 | 1 => orb(cx, cy, s),
            2 => {
                orb(cx + 0.16 * s, cy - 0.14 * s, s * 0.75);
                cloud(cx - 0.05 * s, cy + 0.1 * s, s * 0.9, WHITE);
            }
            3 | 45 | 48 => cloud(cx, cy, s * 1.1, grey),
            _ => {
                cloud(cx, cy - 0.12 * s, s, grey);
                let snow = matches!(code, 71..=77 | 85 | 86);
                for i in -1..=1 {
                    let x = cx + i as f32 * 0.22 * s;
                    if snow {
                        self.dot(x, cy + 0.32 * s, 0.05 * s, WHITE);
                    } else if code >= 95 && i == 0 {
                        self.poly(&[(x + 0.05 * s, cy + 0.12 * s), (x - 0.1 * s, cy + 0.34 * s), (x, cy + 0.34 * s), (x - 0.04 * s, cy + 0.5 * s), (x + 0.12 * s, cy + 0.27 * s), (x + 0.02 * s, cy + 0.27 * s)], sun);
                    } else {
                        self.line((x + 0.04 * s, cy + 0.2 * s), (x - 0.04 * s, cy + 0.42 * s), rgb(0x5fb8ff), 0.06 * s);
                    }
                }
            }
        }
    }
}
