//! Pictures in memory and the "liquid glass": computed once per panel on the CPU and then kept as a bitmap,
//! so it costs nothing while a panel stays open and needs no shaders from an old video card.

/// BGRA, premultiplied.
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// What is behind the panels: a picture whose top left corner is at (ox, oy) on the screen,
/// with `scale` picture pixels per screen pixel.
pub struct Back {
    pub img: Img,
    pub ox: f32,
    pub oy: f32,
    pub scale: f32,
}

impl Img {
    /// Three box blurs, which is close to a Gaussian.
    pub fn blur(&mut self, r: usize) {
        if r == 0 || self.w < 2 || self.h < 2 {
            return;
        }
        let mut tmp = vec![0u8; self.px.len()];
        for _ in 0..3 {
            pass(&self.px, &mut tmp, self.w, self.h, r, 4, self.w * 4);
            pass(&tmp, &mut self.px, self.h, self.w, r, self.w * 4, 4);
        }
    }

    pub fn average(&self) -> [f32; 3] {
        let (mut s, mut n) = ([0u64; 3], 0u64);
        for p in self.px.chunks_exact(4).step_by(7) {
            for i in 0..3 {
                s[i] += p[i] as u64;
            }
            n += 1;
        }
        let n = n.max(1) as f32 * 255.0;
        [s[2] as f32 / n, s[1] as f32 / n, s[0] as f32 / n]
    }

    /// Crop to the shape of w:h around the middle and shrink (area average).
    pub fn cover(&self, w: usize, h: usize) -> Img {
        let k = (self.w as f32 / w as f32).min(self.h as f32 / h as f32);
        let (x0, y0) = ((self.w as f32 - w as f32 * k) / 2.0, (self.h as f32 - h as f32 * k) / 2.0);
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            let ya = ((y0 + y as f32 * k) as usize).min(self.h - 1);
            let yb = ((y0 + (y + 1) as f32 * k).ceil() as usize).clamp(ya + 1, self.h);
            for x in 0..w {
                let xa = ((x0 + x as f32 * k) as usize).min(self.w - 1);
                let xb = ((x0 + (x + 1) as f32 * k).ceil() as usize).clamp(xa + 1, self.w);
                let mut s = [0u32; 4];
                for yy in ya..yb {
                    for p in self.px[(yy * self.w + xa) * 4..(yy * self.w + xb) * 4].chunks_exact(4) {
                        for i in 0..4 {
                            s[i] += p[i] as u32;
                        }
                    }
                }
                let n = ((yb - ya) * (xb - xa)) as u32;
                for i in 0..4 {
                    px[(y * w + x) * 4 + i] = (s[i] / n) as u8;
                }
            }
        }
        Img { w, h, px }
    }

    #[inline]
    fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let x = x.clamp(0.0, (self.w - 1) as f32 - 0.001);
        let y = y.clamp(0.0, (self.h - 1) as f32 - 0.001);
        let (xi, yi) = (x as usize, y as usize);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let a = (yi * self.w + xi) * 4;
        let b = a + self.w * 4;
        let mut o = [0f32; 3];
        for i in 0..3 {
            let t = self.px[a + i] as f32 * (1.0 - fx) + self.px[a + 4 + i] as f32 * fx;
            let u = self.px[b + i] as f32 * (1.0 - fx) + self.px[b + 4 + i] as f32 * fx;
            o[i] = t * (1.0 - fy) + u * fy;
        }
        o
    }
}

fn pass(src: &[u8], dst: &mut [u8], len: usize, lines: usize, r: usize, step: usize, line: usize) {
    let r = r.min(len - 1);
    let n = (2 * r + 1) as u32;
    let mul = (1u32 << 16) / n + 1;
    for l in 0..lines {
        let base = l * line;
        for ch in 0..4 {
            let at = |i: usize| src[base + i * step + ch] as u32;
            let mut sum = at(0) * (r as u32 + 1);
            for i in 1..=r {
                sum += at(i);
            }
            for i in 0..len {
                dst[base + i * step + ch] = ((sum * mul) >> 16).min(255) as u8;
                sum = sum + at((i + r + 1).min(len - 1)) - at(i.saturating_sub(r));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub radius: f32,
    /// colour laid over the glass and its strength
    pub tint: [f32; 4],
    /// how much the edge bends the picture, pixels
    pub bend: f32,
    pub rim: f32,
    pub shadow: f32,
}

/// Renders a panel of w×h screen pixels whose corner is at (sx, sy) on the screen. The result has `m` more
/// pixels on every side, for the shadow.
pub fn lens(back: &Back, sx: f32, sy: f32, w: usize, h: usize, m: usize, l: &Look) -> Img {
    let (tw, th) = (w + 2 * m, h + 2 * m);
    let mut px = vec![0u8; tw * th * 4];
    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
    let r = l.radius.min(hw).min(hh);
    let band = (r * 0.9).clamp(6.0, 26.0);
    let ta = l.tint[3];
    let tint = [l.tint[2] * 255.0 * ta, l.tint[1] * 255.0 * ta, l.tint[0] * 255.0 * ta];
    for y in 0..th {
        let py = y as f32 + 0.5 - m as f32 - hh;
        for x in 0..tw {
            let pxx = x as f32 + 0.5 - m as f32 - hw;
            let (qx, qy) = (pxx.abs() - (hw - r), py.abs() - (hh - r));
            let corner = qx > 0.0 && qy > 0.0;
            let d = if corner { (qx * qx + qy * qy).sqrt() - r } else { qx.max(qy) - r };
            let o = (y * tw + x) * 4;
            if d >= 0.5 {
                if l.shadow > 0.0 && m > 0 {
                    let f = (1.0 - d / m as f32).max(0.0);
                    px[o + 3] = (f * f * l.shadow * 255.0) as u8;
                }
                continue;
            }
            let (mut sxx, mut syy) = (pxx, py);
            let (mut light, mut t) = (0.0, 0.0);
            if d > -band {
                let (nx, ny) = if corner {
                    let q = (qx * qx + qy * qy).sqrt().max(0.001);
                    (qx / q * pxx.signum(), qy / q * py.signum())
                } else if qx > qy {
                    (pxx.signum(), 0.0)
                } else {
                    (0.0, py.signum())
                };
                t = 1.0 + (d / band).min(0.0);
                let push = t * t * t * l.bend;
                sxx -= nx * push;
                syy -= ny * push;
                let edge = (1.0 + (d + 0.4) / 1.5).clamp(0.0, 1.0);
                let facing = (nx * 0.55 + ny * 0.83).abs();
                light = l.rim * (edge * (0.22 + 0.60 * facing * facing) + 0.07 * t * t * t);
            }
            let c = back.img.sample(
                (sx + sxx + hw - back.ox) * back.scale - 0.5,
                (sy + syy + hh - back.oy) * back.scale - 0.5,
            );
            let grey = c[0] * 0.11 + c[1] * 0.59 + c[2] * 0.30;
            let a = (0.5 - d).clamp(0.0, 1.0);
            // the shadow goes on under the soft edge pixel, or a light seam shows there
            let under = (1.0 - a) * l.shadow;
            for i in 0..3 {
                let v = grey + (c[i] - grey) * 1.18;
                let v = v * (1.0 - ta) + tint[i];
                let v = v + (255.0 - v) * light - t * t * 6.0 * (1.0 - light);
                px[o + i] = (v.clamp(0.0, 255.0) * a) as u8;
            }
            px[o + 3] = ((a + under) * 255.0).min(255.0) as u8;
        }
    }
    Img { w: tw, h: th, px }
}
