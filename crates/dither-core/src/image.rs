//! A minimal owned RGBA8 image, independent of any imaging or GUI crate.

/// Row-major RGBA8 image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
}

impl Image {
    /// A new image filled with `fill`.
    pub fn new(width: u32, height: u32, fill: [u8; 4]) -> Self {
        Self {
            width,
            height,
            pixels: vec![fill; (width as usize) * (height as usize)],
        }
    }

    /// Wrap an RGBA8 byte buffer (`width * height * 4` bytes). Returns `None` if the size is wrong.
    pub fn from_rgba8(width: u32, height: u32, bytes: &[u8]) -> Option<Self> {
        if bytes.len() != (width as usize) * (height as usize) * 4 {
            return None;
        }
        let pixels = bytes.as_chunks::<4>().0.to_vec();
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &[[u8; 4]] {
        &self.pixels
    }
    pub fn pixels_mut(&mut self) -> &mut [[u8; 4]] {
        &mut self.pixels
    }

    /// The pixels as a flat RGBA8 byte slice (for textures, encoders, FFI).
    pub fn as_rgba8(&self) -> &[u8] {
        // SAFETY: [u8; 4] has the same layout as 4 consecutive u8.
        unsafe {
            std::slice::from_raw_parts(self.pixels.as_ptr().cast::<u8>(), self.pixels.len() * 4)
        }
    }

    #[inline]
    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        self.pixels[(y as usize) * (self.width as usize) + x as usize]
    }

    #[inline]
    pub fn set(&mut self, x: u32, y: u32, p: [u8; 4]) {
        let w = self.width as usize;
        self.pixels[(y as usize) * w + x as usize] = p;
    }

    /// A copy composited onto black and fully opaque, for formats without transparency.
    pub fn flatten_on_black(&self) -> Image {
        let mut out = self.clone();
        for p in &mut out.pixels {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = (*c as u32 * a / 255) as u8;
            }
            p[3] = 255;
        }
        out
    }

    /// Box-filter downscale by an integer `factor` (edge blocks may be partial).
    pub fn downscale(&self, factor: u32) -> Image {
        let f = factor.max(1);
        let (w, h) = (self.width.div_ceil(f), self.height.div_ceil(f));
        let mut out = Image::new(w, h, [0, 0, 0, 255]);
        for oy in 0..h {
            for ox in 0..w {
                let mut acc = [0u32; 4];
                let mut n = 0u32;
                for y in (oy * f)..((oy + 1) * f).min(self.height) {
                    for x in (ox * f)..((ox + 1) * f).min(self.width) {
                        let p = self.get(x, y);
                        for c in 0..4 {
                            acc[c] += p[c] as u32;
                        }
                        n += 1;
                    }
                }
                out.set(ox, oy, acc.map(|v| ((v + n / 2) / n) as u8));
            }
        }
        out
    }

    /// Nearest-neighbour upscale by `factor`, cropped to `width` x `height`.
    pub fn upscale_nearest(&self, factor: u32, width: u32, height: u32) -> Image {
        let f = factor.max(1);
        let mut out = Image::new(width, height, [0, 0, 0, 255]);
        let mut row = Vec::with_capacity(width as usize);
        let mut row_y = None;
        for (y, dst) in out
            .pixels
            .chunks_exact_mut(width.max(1) as usize)
            .enumerate()
        {
            let sy = (y as u32 / f).min(self.height - 1);
            if row_y != Some(sy) {
                row_y = Some(sy);
                let src = &self.pixels[(sy * self.width) as usize..][..self.width as usize];
                row.clear();
                row.extend((0..width).map(|x| src[(x / f).min(self.width - 1) as usize]));
            }
            dst.copy_from_slice(&row);
        }
        out
    }

    /// A copy grown by `dx`/`dy` at the top left, filled by repeating the edge pixels.
    pub fn pad_top_left(&self, dx: u32, dy: u32) -> Image {
        let (w, h) = (self.width as usize, self.height as usize);
        let (dx, dy) = (dx as usize, dy as usize);
        let mut pixels = Vec::with_capacity((w + dx) * (h + dy));
        for y in 0..h + dy {
            let src = &self.pixels[y.saturating_sub(dy) * w..][..w];
            pixels.extend(std::iter::repeat_n(src[0], dx));
            pixels.extend_from_slice(src);
        }
        Image {
            width: (w + dx) as u32,
            height: (h + dy) as u32,
            pixels,
        }
    }

    /// The `w`×`h` region starting at (`x0`, `y0`).
    pub fn crop(&self, x0: u32, y0: u32, w: u32, h: u32) -> Image {
        let pixels = (y0..y0 + h)
            .flat_map(|y| {
                let start = (y * self.width + x0) as usize;
                &self.pixels[start..start + w as usize]
            })
            .copied()
            .collect();
        Image {
            width: w,
            height: h,
            pixels,
        }
    }
}

/// `color` with opacity `alpha`, covering `coverage` (0..=1) of the pixel, painted over
/// `under`. Alpha is straight (not premultiplied).
pub(crate) fn over(color: crate::Rgb, alpha: u8, coverage: f32, under: [u8; 4]) -> [u8; 4] {
    // The new colour takes the covered share of the pixel, hiding what was there.
    let top = coverage * alpha as f32 / 255.0;
    let kept = (1.0 - coverage) * under[3] as f32 / 255.0;
    let a = top + kept;
    if a <= 0.0 {
        return [color.0, color.1, color.2, 0];
    }
    let mix = |f: u8, b: u8| (b as f32 + (f as f32 - b as f32) * (top / a)).round() as u8;
    [
        mix(color.0, under[0]),
        mix(color.1, under[1]),
        mix(color.2, under[2]),
        (a * 255.0).round() as u8,
    ]
}
