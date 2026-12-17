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
        for y in 0..height {
            for x in 0..width {
                let sx = (x / f).min(self.width - 1);
                let sy = (y / f).min(self.height - 1);
                out.set(x, y, self.get(sx, sy));
            }
        }
        out
    }

    /// A copy grown by `dx`/`dy` at the top left, filled by repeating the edge pixels.
    pub fn pad_top_left(&self, dx: u32, dy: u32) -> Image {
        if dx == 0 && dy == 0 {
            return self.clone();
        }
        let (w, h) = (self.width, self.height);
        let mut out = Image::new(w + dx, h + dy, [0, 0, 0, 255]);
        for y in 0..h + dy {
            for x in 0..w + dx {
                out.set(x, y, self.get(x.saturating_sub(dx), y.saturating_sub(dy)));
            }
        }
        out
    }

    /// The `w`×`h` region starting at (`x0`, `y0`).
    pub fn crop(&self, x0: u32, y0: u32, w: u32, h: u32) -> Image {
        if x0 == 0 && y0 == 0 && self.width == w && self.height == h {
            return self.clone();
        }
        let mut out = Image::new(w, h, [0, 0, 0, 255]);
        for y in 0..h {
            for x in 0..w {
                out.set(x, y, self.get(x + x0, y + y0));
            }
        }
        out
    }
}
