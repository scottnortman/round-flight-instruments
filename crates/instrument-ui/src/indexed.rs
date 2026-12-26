//! Exact RGB565 rendering with one byte per pixel and a per-frame palette.
//!
//! Render only into a frame that scanout has released. Publish its indices and
//! palette together at a frame boundary, and only after `draw_frame` succeeds.
use crate::{raster::Target, render, Snapshot};

pub const PALETTE_LEN: usize = 256;
const LOOKUP_LEN: usize = 2 * PALETTE_LEN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Dimensions,
    PaletteFull,
}

/// Indices and palette written by `draw_frame` are invalid on error. Palette
/// entries contain unmodified RGB565, including antialiased text and bands.
pub fn draw_frame(
    indices: &mut [u8],
    palette: &mut [u16; PALETTE_LEN],
    width: u32,
    height: u32,
    snapshot: Snapshot,
    pattern: bool,
) -> Result<usize, Error> {
    if !(1..=1024).contains(&width)
        || !(1..=1024).contains(&height)
        || indices.len() != (width * height) as usize
    {
        return Err(Error::Dimensions);
    }

    let mut target = IndexedTarget {
        indices,
        palette,
        width: width as i32,
        height: height as i32,
        lookup: [0; LOOKUP_LEN],
        used: 0,
        overflow: false,
    };
    if pattern {
        render::test_pattern(&mut target);
    } else {
        render::draw(&mut target, snapshot);
    }
    if target.overflow {
        return Err(Error::PaletteFull);
    }
    Ok(target.used)
}

/// Expand a block of consecutive indices into a caller-owned RGB565 scanout
/// buffer. Both slices must cover the same block of pixels.
pub fn expand(indices: &[u8], palette: &[u16; PALETTE_LEN], rgb565: &mut [u16]) -> bool {
    if indices.len() != rgb565.len() {
        return false;
    }
    for (&index, pixel) in indices.iter().zip(rgb565) {
        *pixel = palette[index as usize];
    }
    true
}

struct IndexedTarget<'a> {
    indices: &'a mut [u8],
    palette: &'a mut [u16; PALETTE_LEN],
    width: i32,
    height: i32,
    lookup: [u16; LOOKUP_LEN],
    used: usize,
    overflow: bool,
}

impl IndexedTarget<'_> {
    fn index(&mut self, color: u16) -> u8 {
        // Use the high bits of a multiplicative hash to mix nearby RGB565s.
        let mut slot = (u32::from(color).wrapping_mul(0x9e37_79b1) >> 23) as usize;
        loop {
            let entry = self.lookup[slot];
            if entry == 0 {
                if self.used == PALETTE_LEN {
                    self.overflow = true;
                    return 0;
                }
                let index = self.used;
                self.palette[index] = color;
                self.used += 1;
                self.lookup[slot] = self.used as u16;
                return index as u8;
            }
            let index = (entry - 1) as usize;
            if self.palette[index] == color {
                return index as u8;
            }
            slot = (slot + 1) % LOOKUP_LEN;
        }
    }
}

impl Target for IndexedTarget<'_> {
    fn size(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    fn pixel(&mut self, x: i32, y: i32, color: u16) {
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            self.indices[(y * self.width + x) as usize] = self.index(color);
        }
    }

    fn span(&mut self, y: i32, start: i32, end: i32, color: u16) {
        let lo = start.max(0);
        let hi = end.min(self.width);
        if (0..self.height).contains(&y) && lo < hi {
            let index = self.index(color);
            let row = y * self.width;
            self.indices[(row + lo) as usize..(row + hi) as usize].fill(index);
        }
    }

    fn pixels(&mut self, y: i32, start: i32, colors: &[Option<u16>]) {
        let end = start.saturating_add(colors.len().min(i32::MAX as usize) as i32);
        let lo = start.max(0);
        let hi = end.min(self.width);
        if (0..self.height).contains(&y) && lo < hi {
            let row = y * self.width + lo;
            let source = &colors[(lo - start) as usize..(hi - start) as usize];
            for (offset, color) in source.iter().enumerate() {
                if let Some(color) = color {
                    self.indices[row as usize + offset] = self.index(*color);
                }
            }
        }
    }
}
