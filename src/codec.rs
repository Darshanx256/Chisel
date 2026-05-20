use std::collections::HashMap;
use thiserror::Error;

pub const VERSION: u8 = 0x20;
pub const VERSION_V21: u8 = 0x21;
pub const VERSION_V22: u8 = 0x22;
pub const VERSION_V23: u8 = 0x23;

const V23_FLAG_SCANLINE: u8 = 0x01;
const V23_FLAG_GRAYSCALE: u8 = 0x02;
const V23_FLAG_YCOCG: u8 = 0x04;

#[derive(Error, Debug)]
pub enum CodecError {
    #[error("Invalid magic")]
    InvalidMagic,
    #[error("Unsupported version: {0}")]
    UnsupportedVersion(u8),
    #[error("Header too short")]
    HeaderTooShort,
    #[error("Invalid opcode: {0}")]
    InvalidOpcode(u8),
    #[error("Invalid precondition: {0}")]
    InvalidPrecondition(&'static str),
    #[error("Out of bounds: {0}")]
    OutOfBounds(&'static str),
    #[error("Checksum mismatch")]
    ChecksumMismatch,
    #[error("Generic error")]
    Generic,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CslImage {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

impl CslImage {
    pub fn new(width: u16, height: u16, pixels: Vec<u8>) -> Result<Self, CodecError> {
        if pixels.len() != usize::from(width) * usize::from(height) * 4 {
            return Err(CodecError::Generic);
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }
}

struct HashCache {
    entries: [[u8; 4]; 64],
}

impl HashCache {
    fn new() -> Self {
        Self {
            entries: [[0, 0, 0, 0]; 64],
        }
    }
    fn update(&mut self, p: [u8; 4]) {
        let h = self.calculate_hash(p);
        self.entries[h] = p;
    }
    fn check(&self, p: [u8; 4]) -> Option<u8> {
        let h = self.calculate_hash(p);
        (self.entries[h] == p).then_some(h as u8)
    }
    fn get(&self, h: usize) -> [u8; 4] {
        self.entries[h]
    }
    fn calculate_hash(&self, p: [u8; 4]) -> usize {
        let r = p[0] as usize;
        let g = p[1] as usize;
        let b = p[2] as usize;
        let a = p[3] as usize;
        (r * 3 + g * 5 + b * 7 + a * 11) % 64
    }
}

fn morton_decode(index: usize) -> (usize, usize) {
    let mut x = 0;
    let mut y = 0;
    let idx = index as u64;
    for i in 0..16 {
        x |= ((idx >> (2 * i)) & 1) << i;
        y |= ((idx >> (2 * i + 1)) & 1) << i;
    }
    (x as usize, y as usize)
}

fn next_valid_morton(mi: &mut usize, width: usize, height: usize) -> (usize, usize) {
    loop {
        let (x, y) = morton_decode(*mi);
        *mi += 1;
        if x < width && y < height {
            return (x, y);
        }
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u8,
    bit_count: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self {
            data,
            pos,
            bit_buf: 0,
            bit_count: 0,
        }
    }
    fn read_bits(&mut self, n: u8) -> Result<u64, CodecError> {
        let mut res = 0u64;
        for i in 0..n {
            if self.bit_count == 0 {
                if self.pos >= self.data.len() {
                    return Err(CodecError::HeaderTooShort);
                }
                self.bit_buf = self.data[self.pos];
                self.pos += 1;
                self.bit_count = 8;
            }
            let bit = self.bit_buf & 1;
            self.bit_buf >>= 1;
            res |= (bit as u64) << i;
            self.bit_count -= 1;
        }
        Ok(res)
    }
    fn read_u8(&mut self) -> Result<u8, CodecError> {
        self.read_bits(8).map(|v| v as u8)
    }
    fn read_u16_le(&mut self) -> Result<u16, CodecError> {
        let lo = self.read_u8()?;
        let hi = self.read_u8()?;
        Ok(u16::from_le_bytes([lo, hi]))
    }
}

fn elias_gamma_read(reader: &mut BitReader) -> Result<u32, CodecError> {
    let mut l = 0;
    while reader.read_bits(1)? == 0 {
        l += 1;
        if l >= 32 {
            return Err(CodecError::Generic);
        }
    }
    let mut val = 1u32 << l;
    for i in (0..l).rev() {
        if reader.read_bits(1)? == 1 {
            val |= 1 << i;
        }
    }
    Ok(val - 1)
}

fn unsigned_to_signed(u: u32) -> i16 {
    ((u >> 1) as i16) ^ (-((u & 1) as i16))
}
fn signed_to_unsigned(n: i16) -> u32 {
    ((n << 1) ^ (n >> 15)) as u16 as u32
}

struct BitWriter {
    data: Vec<u8>,
    bit_buf: u8,
    bit_count: u8,
}

impl BitWriter {
    fn new(cap: usize) -> Self {
        Self {
            data: Vec::with_capacity(cap),
            bit_buf: 0,
            bit_count: 0,
        }
    }
    fn write_bits(&mut self, val: u64, n: u8) {
        for i in 0..n {
            let bit = (val >> i) & 1;
            self.bit_buf |= (bit as u8) << self.bit_count;
            self.bit_count += 1;
            if self.bit_count == 8 {
                self.data.push(self.bit_buf);
                self.bit_buf = 0;
                self.bit_count = 0;
            }
        }
    }
    fn write_u8(&mut self, val: u8) {
        self.write_bits(val as u64, 8);
    }
    fn write_u16_le(&mut self, val: u16) {
        let b = val.to_le_bytes();
        self.write_u8(b[0]);
        self.write_u8(b[1]);
    }
    fn flush(&mut self) {
        if self.bit_count > 0 {
            self.data.push(self.bit_buf);
            self.bit_buf = 0;
            self.bit_count = 0;
        }
    }
}

fn elias_gamma_write(writer: &mut BitWriter, n: u32) {
    let n = n + 1;
    let l = 31 - n.leading_zeros();
    for _ in 0..l {
        writer.write_bits(0, 1);
    }
    for i in (0..=l).rev() {
        writer.write_bits(((n >> i) & 1) as u64, 1);
    }
}

fn elias_gamma_bits(n: u32) -> u32 {
    let n = n + 1;
    let l = 31 - n.leading_zeros();
    l * 2 + 1
}

fn op_prefix_bits(op: u8, mode: PrefixMode) -> u32 {
    if mode == PrefixMode::V23 {
        return match op {
            0xED => 1,         // PaethDelta (1 bit)
            0x40..=0x7F => 8,  // CacheHit (2 + 6 = 8 bits)
            0xF1 => 3,         // Repeat (3 bits)
            0xC0 => 4,         // LiteralSingle (4 bits)
            0xF2 => 5,         // Transparent Pixel Run (5 bits)
            0xC1..=0xCF => 10, // LiteralRun (6 + 4 = 10 bits)
            0xA0..=0xBF => 12, // SolidRun short (7 + 5 = 12 bits)
            0xF5 => 8,         // Transparent Rectangle Skip (8 bits)
            _ => 16,           // Everything else (8 prefix + 8 payload = 16 bits)
        };
    }
    if mode == PrefixMode::V21 || mode == PrefixMode::V22 {
        return match op {
            0xED => 1,         // PaethDelta (1 bit)
            0x40..=0x7F => 8,  // CacheHit (2 + 6 = 8 bits)
            0xC0 => 3,         // LiteralSingle (3 bits)
            0xC1..=0xCF => 8,  // LiteralRun (4 + 4 = 8 bits)
            0xA0..=0xBF => 10, // SolidRun short (5 + 5 = 10 bits)
            0xF1 => 6,         // Repeat (6 bits)
            0xF2 => 7,         // Transparent Pixel Run (7 bits)
            0xF5 => 8,         // Transparent Rectangle Skip (8 bits)
            0xF8 => 16,        // Grayscale Detection (fallback = 16 bits)
            _ => 16,           // Everything else (8 prefix + 8 payload = 16 bits)
        };
    }
    match op {
        0xED => 1,
        0xC0..=0xCF => 6,
        0x80..=0x9F => 8,
        0xA0..=0xBF => 9,
        0xF2 => 12, // Transparent Pixel Run
        0xF5 => 12, // Transparent Rectangle Skip
        _ => 12,
    }
}

fn is_grayscale_pixel(rgb: [u8; 3]) -> bool {
    rgb[0] == rgb[1] && rgb[1] == rgb[2]
}

fn literal_payload_bits(rgb: [u8; 3], use_grayscale: bool) -> u32 {
    if use_grayscale && is_grayscale_pixel(rgb) {
        8
    } else {
        24
    }
}

fn literal_single_bits(rgb: [u8; 3], mode: PrefixMode, use_grayscale: bool) -> u32 {
    let prefix = op_prefix_bits(0xC0, mode);
    prefix + literal_payload_bits(rgb, use_grayscale)
}

fn write_pixel(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    p: [u8; 4],
) -> Result<(), CodecError> {
    if x >= w || y >= h {
        return Err(CodecError::OutOfBounds("write"));
    }
    let idx = (y * w + x) * 4;
    pixels[idx..idx + 4].copy_from_slice(&p);
    Ok(())
}

fn read_pixel(pixels: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
    let idx = (y * w + x) * 4;
    [
        pixels[idx],
        pixels[idx + 1],
        pixels[idx + 2],
        pixels[idx + 3],
    ]
}

fn paeth_predict(a: [u8; 4], b: [u8; 4], c: [u8; 4]) -> [u8; 4] {
    let mut res = [0u8; 4];
    for i in 0..4 {
        let iv_a = a[i] as i16;
        let iv_b = b[i] as i16;
        let iv_c = c[i] as i16;
        let p = iv_a + iv_b - iv_c;
        let pa = (p - iv_a).abs();
        let pb = (p - iv_b).abs();
        let pc = (p - iv_c).abs();
        res[i] = if pa <= pb && pa <= pc {
            a[i]
        } else if pb <= pc {
            b[i]
        } else {
            c[i]
        };
    }
    res
}

fn transform_ycocg_r_rgba(pixels: &mut [u8]) {
    for p in pixels.chunks_exact_mut(4) {
        let r = p[0] as i16;
        let g = p[1] as i16;
        let b = p[2] as i16;
        let co = r - b;
        let t = b + (co >> 1);
        let cg = g - t;
        let y = t + (cg >> 1);
        p[0] = y as u8;
        p[1] = co as u8;
        p[2] = cg as u8;
    }
}

fn inverse_ycocg_r_rgba(pixels: &mut [u8]) {
    for p in pixels.chunks_exact_mut(4) {
        let y = p[0] as i16;
        let co = (p[1] as i8) as i16;
        let cg = (p[2] as i8) as i16;
        let t = y - (cg >> 1);
        let g = cg + t;
        let b = t - (co >> 1);
        let r = b + co;
        p[0] = r as u8;
        p[1] = g as u8;
        p[2] = b as u8;
    }
}

// Function to detect transparent rectangles in 2D space
fn find_transparent_rectangle(
    pixels: &[u8],
    width: usize,
    height: usize,
    start_x: usize,
    start_y: usize,
) -> Option<(usize, usize)> {
    // Check if the starting position is transparent
    if start_x >= width || start_y >= height {
        return None;
    }

    let idx = (start_y * width + start_x) * 4;
    if pixels[idx + 3] != 0 {
        return None; // Not transparent
    }

    // Find maximum width of transparent rectangle starting at this position
    let mut max_width = 0;
    while start_x + max_width < width {
        let idx = (start_y * width + start_x + max_width) * 4;
        if pixels[idx + 3] != 0 {
            break;
        }
        max_width += 1;
    }

    if max_width == 0 {
        return None;
    }

    // Find maximum height for this width
    let mut max_height = 1;
    while start_y + max_height < height {
        let mut row_transparent = true;
        for x in 0..max_width {
            if start_x + x >= width {
                break;
            }
            let idx = ((start_y + max_height) * width + start_x + x) * 4;
            if pixels[idx + 3] != 0 {
                row_transparent = false;
                break;
            }
        }
        if !row_transparent {
            break;
        }
        max_height += 1;
    }

    // Only return if we have a meaningful rectangle (at least 2x2)
    if max_width >= 2 && max_height >= 2 && max_width * max_height >= 8 {
        Some((max_width, max_height))
    } else {
        None
    }
}

fn emit_prefix(writer: &mut BitWriter, op: u8) {
    match op {
        0xED => {
            writer.write_bits(0, 1);
        }
        0xC0..=0xCF => {
            writer.write_bits(0b01, 2);
            writer.write_bits((op - 0xC0) as u64, 4);
        }
        0x80..=0x9F => {
            writer.write_bits(0b011, 3);
            writer.write_bits((op - 0x80) as u64, 5);
        }
        0xA0..=0xBF => {
            writer.write_bits(0b0111, 4);
            writer.write_bits((op - 0xA0) as u64, 5);
        }
        _ => {
            writer.write_bits(0b1111, 4);
            writer.write_bits(op as u64, 8);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PrefixMode {
    V20,
    V21,
    V22,
    V23,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Traversal {
    Morton,
    Scanline,
}

fn emit_prefix_mode(writer: &mut BitWriter, op: u8, mode: PrefixMode) {
    if mode == PrefixMode::V23 {
        match op {
            0xED => writer.write_bits(0, 1),
            0x40..=0x7F => {
                writer.write_bits(1, 2);
                writer.write_bits((op - 0x40) as u64, 6);
            }
            0xF1 => writer.write_bits(3, 3), // 0b011
            0xC0 => writer.write_bits(7, 4), // 0b0111
            0xF2 => writer.write_bits(15, 5), // 0b01111
            0xC1..=0xCF => {
                writer.write_bits(31, 6); // 0b011111
                writer.write_bits((op - 0xC1) as u64, 4);
            }
            0xA0..=0xBF => {
                writer.write_bits(63, 7); // 0b0111111
                writer.write_bits((op - 0xA0) as u64, 5);
            }
            0xF5 => {
                writer.write_bits(127, 8); // 0b01111111
            }
            _ => {
                writer.write_bits(255, 8);
                writer.write_bits(op as u64, 8);
            }
        }
        return;
    }
    if mode == PrefixMode::V21 || mode == PrefixMode::V22 {
        match op {
            0xED => {
                writer.write_bits(0, 1);
            }
            0x40..=0x7F => {
                writer.write_bits(1, 2);
                writer.write_bits((op - 0x40) as u64, 6);
            }
            0xC0 => {
                writer.write_bits(3, 3);
            }
            0xC1..=0xCF => {
                writer.write_bits(7, 4);
                writer.write_bits((op - 0xC1) as u64, 4);
            }
            0xA0..=0xBF => {
                writer.write_bits(15, 5);
                writer.write_bits((op - 0xA0) as u64, 5);
            }
            0xF1 => {
                writer.write_bits(31, 5);
                writer.write_bits(0, 1);
            }
            0xF2 => {
                // Transparent Pixel Run
                writer.write_bits(31, 5);
                writer.write_bits(1, 1);
                writer.write_bits(0, 1);
            }
            0xF5 => {
                // Transparent Rectangle Skip
                writer.write_bits(31, 5);
                writer.write_bits(1, 1);
                writer.write_bits(1, 1);
                writer.write_bits(0, 1);
            }
            _ => {
                writer.write_bits(31, 5);
                writer.write_bits(1, 1);
                writer.write_bits(1, 1);
                writer.write_bits(1, 1);
                writer.write_bits(op as u64, 8);
            }
        }
        return;
    }
    emit_prefix(writer, op);
}

fn read_opcode(cursor: &mut BitReader<'_>, mode: PrefixMode) -> Result<u8, CodecError> {
    if mode == PrefixMode::V23 {
        if cursor.read_bits(1)? == 0 {
            return Ok(0xED);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0x40 + cursor.read_bits(6)? as u8);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xF1);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xC0);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xF2);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xC1 + cursor.read_bits(4)? as u8);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xA0 + cursor.read_bits(5)? as u8);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xF5);
        }
        return Ok(cursor.read_bits(8)? as u8);
    }
    if mode == PrefixMode::V21 || mode == PrefixMode::V22 {
        if cursor.read_bits(1)? == 0 {
            return Ok(0xED);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0x40 + cursor.read_bits(6)? as u8);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xC0);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xC1 + cursor.read_bits(4)? as u8);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xA0 + cursor.read_bits(5)? as u8);
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xF1);
        }
        // Check for new transparent opcodes
        if cursor.read_bits(1)? == 0 {
            return Ok(0xF2); // Transparent Pixel Run
        }
        if cursor.read_bits(1)? == 0 {
            return Ok(0xF5); // Transparent Rectangle Skip
        }
        return Ok(cursor.read_bits(8)? as u8);
    }

    let prefix = cursor.read_bits(1)?;
    let opcode = if prefix == 0 {
        0xED
    } else {
        let prefix2 = cursor.read_bits(1)?;
        if prefix2 == 0 {
            0xC0 + cursor.read_bits(4)? as u8
        } else {
            let prefix3 = cursor.read_bits(1)?;
            if prefix3 == 0 {
                0x80 + cursor.read_bits(5)? as u8
            } else {
                let prefix4 = cursor.read_bits(1)?;
                if prefix4 == 0 {
                    0xA0 + cursor.read_bits(5)? as u8
                } else {
                    cursor.read_bits(8)? as u8
                }
            }
        }
    };
    Ok(opcode)
}

fn hash_4_flat(flat: &[u32], pos: usize) -> u32 {
    let mut h = 0u32;
    for i in 0..4 {
        h = h.wrapping_mul(31).wrapping_add(flat[pos + i]);
    }
    h
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = 0u32.wrapping_sub(crc & 1);
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn build_morton_order(width: usize, height: usize, total: usize) -> Vec<(usize, usize)> {
    let mut order = Vec::with_capacity(total);
    let mut mi = 0usize;
    while order.len() < total {
        let (x, y) = morton_decode(mi);
        mi += 1;
        if x < width && y < height {
            order.push((x, y));
        }
    }
    order
}

fn build_scanline_order(width: usize, height: usize, total: usize) -> Vec<(usize, usize)> {
    let mut order = Vec::with_capacity(total);
    for y in 0..height {
        for x in 0..width {
            order.push((x, y));
        }
    }
    order
}

fn build_traversal_order(
    width: usize,
    height: usize,
    total: usize,
    traversal: Traversal,
) -> Vec<(usize, usize)> {
    match traversal {
        Traversal::Morton => build_morton_order(width, height, total),
        Traversal::Scanline => build_scanline_order(width, height, total),
    }
}

pub fn decode_csl(data: &[u8]) -> Result<CslImage, CodecError> {
    let mut cursor = BitReader::new(data, 0);
    let c = cursor.read_u8()?;
    let s = cursor.read_u8()?;
    let l = cursor.read_u8()?;
    if c != b'C' || s != b'S' || l != b'L' {
        return Err(CodecError::InvalidMagic);
    }
    let version = cursor.read_u8()?;
    if version != VERSION && version != VERSION_V21 && version != VERSION_V22 && version != VERSION_V23 {
        return Err(CodecError::UnsupportedVersion(version));
    }
    let mode = if version == VERSION_V23 {
        PrefixMode::V23
    } else if version == VERSION_V22 {
        PrefixMode::V22
    } else if version == VERSION_V21 {
        PrefixMode::V21
    } else {
        PrefixMode::V20
    };
    let width = cursor.read_u16_le()?;
    let height = cursor.read_u16_le()?;
    let total = width as usize * height as usize;
    let (use_grayscale, use_ycocg, traversal) = if version == VERSION_V23 {
        let flags = cursor.read_u8()?;
        let expected_crc = u32::from_le_bytes([
            cursor.read_u8()?,
            cursor.read_u8()?,
            cursor.read_u8()?,
            cursor.read_u8()?,
        ]);
        if cursor.bit_count != 0 || cursor.pos > data.len() {
            return Err(CodecError::HeaderTooShort);
        }
        let payload = &data[cursor.pos..];
        if crc32_ieee(payload) != expected_crc {
            return Err(CodecError::ChecksumMismatch);
        }
        (
            flags & V23_FLAG_GRAYSCALE != 0,
            flags & V23_FLAG_YCOCG != 0,
            if flags & V23_FLAG_SCANLINE != 0 {
                Traversal::Scanline
            } else {
                Traversal::Morton
            },
        )
    } else if version == VERSION_V21 || version == VERSION_V22 {
        (cursor.read_bits(1)? == 1, false, Traversal::Morton)
    } else {
        (false, false, Traversal::Morton)
    };
    let mut image = CslImage::new(width, height, vec![0; width as usize * height as usize * 4])?;
    let mut current_alpha = 255u8;
    let mut cache = HashCache::new();
    let mut count = 0;
    let mut flat_cache = Vec::with_capacity(total);
    let traversal_order = build_traversal_order(width as usize, height as usize, total, traversal);
    let mut morton_rank = vec![usize::MAX; total];
    for (idx, &(x, y)) in traversal_order.iter().enumerate() {
        morton_rank[y * width as usize + x] = idx;
    }

    while count < total {
        let opcode = read_opcode(&mut cursor, mode)?;

        match opcode {
            0xFF => {
                current_alpha = cursor.read_u8()?;
            }
            0x40..=0x7F => {
                let (tx, ty) = traversal_order[count];
                let p = cache.get(opcode as usize - 0x40);
                write_pixel(
                    &mut image.pixels,
                    width as usize,
                    height as usize,
                    tx,
                    ty,
                    p,
                )?;
                flat_cache.push(u32::from_le_bytes(p));
                cache.update(p);
                current_alpha = p[3];
                count += 1;
            }
            0xA0..=0xBF => {
                let len = usize::from(opcode - 0xA0) + 1;
                if count + len > total {
                    return Err(CodecError::OutOfBounds("solid run exceeds image"));
                }
                let rgb = if use_grayscale {
                    let y = cursor.read_u8()?;
                    [y, y, y]
                } else {
                    [cursor.read_u8()?, cursor.read_u8()?, cursor.read_u8()?]
                };
                for _ in 0..len {
                    let (tx, ty) = traversal_order[count];
                    let p = [rgb[0], rgb[1], rgb[2], current_alpha];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        p,
                    )?;
                    flat_cache.push(u32::from_le_bytes(p));
                    cache.update(p);
                    current_alpha = p[3];
                    count += 1;
                }
            }
            0xED => {
                let (tx, ty) = traversal_order[count];
                let dg = unsigned_to_signed(elias_gamma_read(&mut cursor)?);
                let dr = unsigned_to_signed(elias_gamma_read(&mut cursor)?);
                let db = unsigned_to_signed(elias_gamma_read(&mut cursor)?);
                let left = if tx > 0 && morton_rank[ty * width as usize + (tx - 1)] < count {
                    flat_cache[morton_rank[ty * width as usize + (tx - 1)]].to_le_bytes()
                } else {
                    [0, 0, 0, 0]
                };
                let top = if ty > 0 && morton_rank[(ty - 1) * width as usize + tx] < count {
                    flat_cache[morton_rank[(ty - 1) * width as usize + tx]].to_le_bytes()
                } else {
                    [0, 0, 0, 0]
                };
                let topleft = if tx > 0
                    && ty > 0
                    && morton_rank[(ty - 1) * width as usize + (tx - 1)] < count
                {
                    flat_cache[morton_rank[(ty - 1) * width as usize + (tx - 1)]].to_le_bytes()
                } else {
                    [0, 0, 0, 0]
                };
                let p_pred = paeth_predict(left, top, topleft);
                let da = if mode == PrefixMode::V22 || mode == PrefixMode::V23 {
                    if cursor.read_bits(1)? == 0 {
                        (current_alpha as i16) - (p_pred[3] as i16)
                    } else {
                        unsigned_to_signed(elias_gamma_read(&mut cursor)?)
                    }
                } else {
                    0
                };
                let g = p_pred[1].wrapping_add(dg as u8);
                let dr_pred = p_pred[0] as i16 - p_pred[1] as i16;
                let db_pred = p_pred[2] as i16 - p_pred[1] as i16;
                let r = g.wrapping_add((dr_pred + dr) as u8);
                let b = g.wrapping_add((db_pred + db) as u8);
                let a = p_pred[3].wrapping_add(da as u8);
                let rgb = [r, g, b];
                current_alpha = a;
                let p = [rgb[0], rgb[1], rgb[2], a];
                write_pixel(
                    &mut image.pixels,
                    width as usize,
                    height as usize,
                    tx,
                    ty,
                    p,
                )?;
                flat_cache.push(u32::from_le_bytes(p));
                cache.update(p);
                count += 1;
            }
            0xC8..=0xCF if mode == PrefixMode::V20 => {
                let len = usize::from(opcode - 0xC8) + 1;
                if count + len > total {
                    return Err(CodecError::OutOfBounds("literal RGBA run exceeds image"));
                }
                for _ in 0..len {
                    let (tx, ty) = traversal_order[count];
                    let p = [
                        cursor.read_u8()?,
                        cursor.read_u8()?,
                        cursor.read_u8()?,
                        cursor.read_u8()?,
                    ];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        p,
                    )?;
                    flat_cache.push(u32::from_le_bytes(p));
                    cache.update(p);
                    current_alpha = p[3];
                    count += 1;
                }
            }
            0xC0..=0xC7 if mode == PrefixMode::V20 => {
                let len = usize::from(opcode - 0xC0) + 1;
                if count + len > total {
                    return Err(CodecError::OutOfBounds("literal RGB run exceeds image"));
                }
                for _ in 0..len {
                    let (tx, ty) = traversal_order[count];
                    let rgb = [cursor.read_u8()?, cursor.read_u8()?, cursor.read_u8()?];
                    let p = [rgb[0], rgb[1], rgb[2], current_alpha];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        p,
                    )?;
                    flat_cache.push(u32::from_le_bytes(p));
                    cache.update(p);
                    count += 1;
                }
            }
            0xC0..=0xDF => {
                let base = if opcode >= 0xD0 { 0xD0 } else { 0xC0 };
                let len = usize::from(opcode - base) + 1;
                if count + len > total {
                    return Err(CodecError::OutOfBounds("literal RGB run exceeds image"));
                }
                for _ in 0..len {
                    let (tx, ty) = traversal_order[count];
                    let rgb = if use_grayscale {
                        let y = cursor.read_u8()?;
                        [y, y, y]
                    } else {
                        [cursor.read_u8()?, cursor.read_u8()?, cursor.read_u8()?]
                    };
                    let p = [rgb[0], rgb[1], rgb[2], current_alpha];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        p,
                    )?;
                    flat_cache.push(u32::from_le_bytes(p));
                    cache.update(p);
                    current_alpha = p[3];
                    count += 1;
                }
            }
            0xE4..=0xEB => {
                let len = usize::from(opcode - 0xE4) + 1;
                if count + len > total {
                    return Err(CodecError::OutOfBounds("literal RGBA run exceeds image"));
                }
                for _ in 0..len {
                    let (tx, ty) = traversal_order[count];
                    let p = [
                        cursor.read_u8()?,
                        cursor.read_u8()?,
                        cursor.read_u8()?,
                        cursor.read_u8()?,
                    ];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        p,
                    )?;
                    flat_cache.push(u32::from_le_bytes(p));
                    cache.update(p);
                    current_alpha = p[3];
                    count += 1;
                }
            }
            0xF3 => {
                let dist = elias_gamma_read(&mut cursor)? as usize;
                let len = elias_gamma_read(&mut cursor)? as usize;
                if dist == 0 || len == 0 {
                    return Err(CodecError::InvalidPrecondition("F3 dist/len must be > 0"));
                }
                if count + len > total {
                    return Err(CodecError::OutOfBounds("LZ run exceeds image"));
                }
                let start = flat_cache
                    .len()
                    .checked_sub(dist)
                    .ok_or(CodecError::Generic)?;
                for i in 0..len {
                    let p_val = flat_cache[start + i];
                    let p = p_val.to_le_bytes();
                    let (tx, ty) = traversal_order[count];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        p,
                    )?;
                    flat_cache.push(p_val);
                    cache.update(p);
                    current_alpha = p[3];
                    count += 1;
                }
            }
            0xF1 => {
                let len = elias_gamma_read(&mut cursor)? as usize;
                if count + len > total {
                    return Err(CodecError::OutOfBounds("Repeat run exceeds image"));
                }
                let p = if count > 0 {
                    flat_cache[count - 1].to_le_bytes()
                } else {
                    [0, 0, 0, 0]
                };
                for _ in 0..len {
                    let (tx, ty) = traversal_order[count];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        p,
                    )?;
                    flat_cache.push(u32::from_le_bytes(p));
                    cache.update(p);
                    current_alpha = p[3];
                    count += 1;
                }
            }
            0xF0 => {
                let rgb = if use_grayscale {
                    let y = cursor.read_u8()?;
                    [y, y, y]
                } else {
                    [cursor.read_u8()?, cursor.read_u8()?, cursor.read_u8()?]
                };
                let len = elias_gamma_read(&mut cursor)? as usize;
                if len == 0 {
                    return Err(CodecError::InvalidPrecondition("F0 len must be > 0"));
                }
                if count + len > total {
                    return Err(CodecError::OutOfBounds("F0 run exceeds image"));
                }
                for _ in 0..len {
                    let (tx, ty) = traversal_order[count];
                    let p = [rgb[0], rgb[1], rgb[2], current_alpha];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        p,
                    )?;
                    flat_cache.push(u32::from_le_bytes(p));
                    cache.update(p);
                    count += 1;
                }
            }
            0xF2 => {
                // Transparent pixel run
                let len = elias_gamma_read(&mut cursor)? as usize;
                if count + len > total {
                    return Err(CodecError::OutOfBounds(
                        "transparent pixel run exceeds image",
                    ));
                }
                let transparent_pixel = [0, 0, 0, 0];
                for _ in 0..len {
                    let (tx, ty) = traversal_order[count];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        transparent_pixel,
                    )?;
                    flat_cache.push(u32::from_le_bytes(transparent_pixel));
                    // Note: Don't update cache for transparent pixels
                    current_alpha = transparent_pixel[3];
                    count += 1;
                }
            }
            0xF5 => {
                // Transparent rectangle skip
                let rect_width = elias_gamma_read(&mut cursor)? as usize;
                let rect_height = elias_gamma_read(&mut cursor)? as usize;
                let transparent_pixel = [0, 0, 0, 0];
                for _ in 0..(rect_width * rect_height) {
                    // Simplified implementation - would need proper Morton order handling
                    let (tx, ty) = traversal_order[count];
                    write_pixel(
                        &mut image.pixels,
                        width as usize,
                        height as usize,
                        tx,
                        ty,
                        transparent_pixel,
                    )?;
                    flat_cache.push(u32::from_le_bytes(transparent_pixel));
                    current_alpha = transparent_pixel[3];
                    count += 1;
                }
            }
            _ => return Err(CodecError::InvalidOpcode(opcode)),
        }
    }
    if use_ycocg {
        inverse_ycocg_r_rgba(&mut image.pixels);
    }
    Ok(image)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PipelineStep {
    Lz77,
    RepeatRun,
    Cache,
    SolidRun,
    Paeth,
    LiteralRun,
    PackedLiteral,
    MultiPredictor,
}

pub struct PipelineConfig {
    pub steps: Vec<PipelineStep>,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            steps: vec![
                PipelineStep::RepeatRun,
                PipelineStep::SolidRun,
                PipelineStep::Lz77,
                PipelineStep::Paeth,
                PipelineStep::Cache,
                PipelineStep::LiteralRun,
            ],
        }
    }
}

fn encode_csl_with_mode<F>(
    image: &CslImage,
    mut progress_cb: F,
    mode: PrefixMode,
    version: u8,
    config: &PipelineConfig,
    traversal: Traversal,
) -> Result<Vec<u8>, CodecError>
where
    F: FnMut(usize),
{
    let width = image.width as usize;
    let height = image.height as usize;
    let total = width * height;
    let mut out = BitWriter::new(total * 4);
    out.write_u8(b'C');
    out.write_u8(b'S');
    out.write_u8(b'L');
    out.write_u8(version);
    out.write_u16_le(image.width);
    out.write_u16_le(image.height);

    let mut use_grayscale = false;
    let use_ycocg = false;
    let mut transformed_pixels = image.pixels.clone();
    if use_ycocg {
        transform_ycocg_r_rgba(&mut transformed_pixels);
    }
    let v23_crc_pos = if version == VERSION_V23 {
        use_grayscale = image
            .pixels
            .chunks_exact(4)
            .all(|p| p[0] == p[1] && p[1] == p[2]);
        let mut flags = 0u8;
        if traversal == Traversal::Scanline {
            flags |= V23_FLAG_SCANLINE;
        }
        if use_grayscale {
            flags |= V23_FLAG_GRAYSCALE;
        }
        if use_ycocg {
            flags |= V23_FLAG_YCOCG;
        }
        out.write_u8(flags);
        let crc_pos = out.data.len();
        out.write_u8(0);
        out.write_u8(0);
        out.write_u8(0);
        out.write_u8(0);
        Some(crc_pos)
    } else if version == VERSION_V21 || version == VERSION_V22 {
        use_grayscale = image
            .pixels
            .chunks_exact(4)
            .all(|p| p[0] == p[1] && p[1] == p[2]);
        out.write_bits(if use_grayscale { 1 } else { 0 }, 1);
        None
    } else {
        None
    };

    let pixels = transformed_pixels;

    let traversal_order = build_traversal_order(width, height, total, traversal);
    let mut flat = Vec::with_capacity(total);
    for &(tx, ty) in &traversal_order {
        let mut p = read_pixel(&pixels, width, tx, ty);
        if p[3] == 0 {
            p = [0, 0, 0, 0];
        }
        flat.push(u32::from_le_bytes(p));
    }
    let mut morton_rank = vec![usize::MAX; total];
    for (idx, &(tx, ty)) in traversal_order.iter().enumerate() {
        morton_rank[ty * width + tx] = idx;
    }

    let mut current_alpha = 255u8;
    let mut cache = HashCache::new();
    let mut window: HashMap<u32, Vec<usize>> = HashMap::with_capacity(16384);
    let mut count = 0usize;

    while count < total {
        if count % 1024 == 0 {
            progress_cb(count);
        }
        let pos = count;
        let p_val = flat[pos];
        let p = p_val.to_le_bytes();
        let rgb = [p[0], p[1], p[2]];

        // RGBA Literal Run (Optimization for unstable alpha)
        if p[3] != current_alpha {
            let mut run = 1usize;
            while pos + run < total && run < 8 {
                let np = flat[pos + run].to_le_bytes();
                if cache.check(np).is_some() {
                    break;
                }
                run += 1;
            }
            if run >= 2 {
                let opcode = if mode == PrefixMode::V20 {
                    0xC8 + (run as u8 - 1)
                } else {
                    0xE4 + (run as u8 - 1)
                };
                emit_prefix_mode(&mut out, opcode, mode);
                for i in 0..run {
                    let lp = flat[pos + i].to_le_bytes();
                    out.write_u8(lp[0]);
                    out.write_u8(lp[1]);
                    out.write_u8(lp[2]);
                    out.write_u8(lp[3]);
                    cache.update(lp);
                    current_alpha = lp[3];
                    if pos + i + 4 <= total {
                        let h = hash_4_flat(&flat, pos + i);
                        window.entry(h).or_default().push(pos + i);
                    }
                }
                count += run;
                continue;
            }
        }

        // Transparent Pixel Run Detection (NEW)
        if p[3] == 0 && version >= VERSION_V22 {
            // Check for consecutive transparent pixels in Morton order
            let mut transparent_run = 1;
            let mut check_pos = pos + 1;
            while check_pos < total
                && flat[check_pos].to_le_bytes()[3] == 0
                && transparent_run < 255
            {
                transparent_run += 1;
                check_pos += 1;
            }

            // If we have enough transparent pixels, use the new opcode
            if transparent_run >= 4 {
                emit_prefix_mode(&mut out, 0xF2, mode);
                elias_gamma_write(&mut out, transparent_run as u32);

                // Update state for all the transparent pixels
                for i in 0..transparent_run {
                    if pos + i < total {
                        if pos + i + 4 <= total {
                            let h = hash_4_flat(&flat, pos + i);
                            window.entry(h).or_default().push(pos + i);
                        }
                    }
                }
                count += transparent_run;
                continue;
            }

            // Check for transparent rectangles at this position
            let (tx, ty) = traversal_order[pos];
            if let Some((rect_width, rect_height)) =
                find_transparent_rectangle(&pixels, width, height, tx, ty)
            {
                // Use rectangle skip opcode if it's beneficial (at least 16 pixels)
                if rect_width * rect_height >= 16 {
                    emit_prefix_mode(&mut out, 0xF5, mode);
                    elias_gamma_write(&mut out, rect_width as u32);
                    elias_gamma_write(&mut out, rect_height as u32);

                    // Update state for all the transparent pixels in the rectangle
                    for y in 0..rect_height {
                        for x in 0..rect_width {
                            if ty + y < height && tx + x < width {
                                // Find the linear index for this position
                                let idx = (ty + y) * width + tx + x;
                                if idx < total {
                                    // In the encoding loop, we need to update our tracking
                                    // For rectangle encoding, we'll skip these pixels in the main loop
                                    // by incrementing count appropriately
                                }
                            }
                        }
                    }
                    count += rect_width * rect_height;
                    continue;
                }
            }
        }

        let mut step_done = false;
        for step in &config.steps {
            match step {
                PipelineStep::RepeatRun => {
                    let mut run_len = 0usize;
                    if count > 0 {
                        let prev_p = flat[pos - 1];
                        while pos + run_len < total
                            && flat[pos + run_len] == prev_p
                            && run_len < 65535
                        {
                            run_len += 1;
                        }
                    }
                    if run_len >= 2 {
                        emit_prefix_mode(&mut out, 0xF1, mode);
                        elias_gamma_write(&mut out, run_len as u32);
                        for i in 0..run_len {
                            let lp = flat[pos + i].to_le_bytes();
                            cache.update(lp);
                            if pos + i + 4 <= total {
                                let h = hash_4_flat(&flat, pos + i);
                                window.entry(h).or_default().push(pos + i);
                            }
                        }
                        count += run_len;
                        step_done = true;
                        break;
                    }
                }
                PipelineStep::Paeth => {
                    let (tx, ty) = traversal_order[pos];
                    if tx > 0 || ty > 0 {
                        let left = if tx > 0 && morton_rank[ty * width + (tx - 1)] < pos {
                            flat[morton_rank[ty * width + (tx - 1)]].to_le_bytes()
                        } else {
                            [0, 0, 0, 0]
                        };
                        let top = if ty > 0 && morton_rank[(ty - 1) * width + tx] < pos {
                            flat[morton_rank[(ty - 1) * width + tx]].to_le_bytes()
                        } else {
                            [0, 0, 0, 0]
                        };
                        let topleft =
                            if tx > 0 && ty > 0 && morton_rank[(ty - 1) * width + (tx - 1)] < pos {
                                flat[morton_rank[(ty - 1) * width + (tx - 1)]].to_le_bytes()
                            } else {
                                [0, 0, 0, 0]
                            };
                        let pr = paeth_predict(left, top, topleft);
                        let dg = rgb[1] as i16 - pr[1] as i16;
                        let dr = (rgb[0] as i16 - rgb[1] as i16) - (pr[0] as i16 - pr[1] as i16);
                        let db = (rgb[2] as i16 - rgb[1] as i16) - (pr[2] as i16 - pr[1] as i16);
                        let da = p[3] as i16 - pr[3] as i16;

                        if mode != PrefixMode::V22 && mode != PrefixMode::V23 && p[3] != pr[3] {
                            continue;
                        }

                        let mut ed_bits = op_prefix_bits(0xED, mode)
                            + elias_gamma_bits(signed_to_unsigned(dg))
                            + elias_gamma_bits(signed_to_unsigned(dr))
                            + elias_gamma_bits(signed_to_unsigned(db));

                        if mode == PrefixMode::V22 || mode == PrefixMode::V23 {
                            if p[3] == current_alpha {
                                ed_bits += 1;
                            } else {
                                ed_bits += 1 + elias_gamma_bits(signed_to_unsigned(da));
                            }
                        }

                        let mut fallback_bits = literal_single_bits(rgb, mode, use_grayscale);
                        if p[3] != current_alpha {
                            fallback_bits += op_prefix_bits(0xFF, mode) + 8;
                        }

                        if ed_bits < fallback_bits {
                            if mode != PrefixMode::V22 && mode != PrefixMode::V23 && p[3] != current_alpha {
                                emit_prefix_mode(&mut out, 0xFF, mode);
                                out.write_u8(p[3]);
                                current_alpha = p[3];
                            }
                            emit_prefix_mode(&mut out, 0xED, mode);
                            elias_gamma_write(&mut out, signed_to_unsigned(dg));
                            elias_gamma_write(&mut out, signed_to_unsigned(dr));
                            elias_gamma_write(&mut out, signed_to_unsigned(db));
                            if mode == PrefixMode::V22 || mode == PrefixMode::V23 {
                                if p[3] == current_alpha {
                                    out.write_bits(0, 1);
                                } else {
                                    out.write_bits(1, 1);
                                    elias_gamma_write(&mut out, signed_to_unsigned(da));
                                }
                            }
                            cache.update(p);
                            current_alpha = p[3];
                            if pos + 4 <= total {
                                let h = hash_4_flat(&flat, pos);
                                window.entry(h).or_default().push(pos);
                            }
                            count += 1;
                            step_done = true;
                            break;
                        }
                    }
                }
                PipelineStep::Lz77 => {
                    let mut match_found = None;
                    if pos + 4 <= total {
                        let wh = hash_4_flat(&flat, pos);
                        if let Some(bucket) = window.get(&wh) {
                            let mut search_count = 0;
                            for &match_pos in bucket.iter().rev() {
                                if search_count >= 2048 {
                                    break;
                                }
                                search_count += 1;
                                let dist = pos - match_pos;
                                if dist > 65535 {
                                    continue;
                                }
                                let mut len = 4;
                                if flat[match_pos].to_le_bytes()[3] != current_alpha {
                                    continue;
                                }
                                while pos + len < total
                                    && len < dist
                                    && flat[pos + len] == flat[match_pos + len]
                                    && flat[pos + len].to_le_bytes()[3] == current_alpha
                                    && len < 65535
                                {
                                    len += 1;
                                }
                                if len >= 12 {
                                    match_found = Some((dist, len));
                                    break;
                                }
                            }
                        }
                    }
                    if let Some((dist, len)) = match_found {
                        emit_prefix_mode(&mut out, 0xF3, mode);
                        elias_gamma_write(&mut out, dist as u32);
                        elias_gamma_write(&mut out, len as u32);
                        for i in 0..len {
                            let lp = flat[pos + i].to_le_bytes();
                            cache.update(lp);
                            if pos + i + 4 <= total {
                                let h = hash_4_flat(&flat, pos + i);
                                window.entry(h).or_default().push(pos + i);
                            }
                        }
                        current_alpha = flat[pos + len - 1].to_le_bytes()[3];
                        count += len;
                        step_done = true;
                        break;
                    }
                }
                PipelineStep::Cache => {
                    if let Some(slot) = cache.check(p) {
                        emit_prefix_mode(&mut out, 0x40 + slot, mode);
                        cache.update(p);
                        current_alpha = p[3];
                        if pos + 4 <= total {
                            let h = hash_4_flat(&flat, pos);
                            window.entry(h).or_default().push(pos);
                        }
                        count += 1;
                        step_done = true;
                        break;
                    }
                }
                _ => {
                    // SolidRun and LiteralRun require alpha to match.
                    if p[3] == current_alpha {
                        match step {
                            PipelineStep::SolidRun => {
                                let mut solid_len = 1usize;
                                while pos + solid_len < total
                                    && flat[pos + solid_len] == p_val
                                    && solid_len < 65535
                                {
                                    solid_len += 1;
                                }
                                if solid_len > 32 {
                                    emit_prefix_mode(&mut out, 0xF0, mode);
                                    if use_grayscale {
                                        out.write_u8(rgb[0]);
                                    } else {
                                        out.write_u8(rgb[0]);
                                        out.write_u8(rgb[1]);
                                        out.write_u8(rgb[2]);
                                    }
                                    elias_gamma_write(&mut out, solid_len as u32);
                                    for i in 0..solid_len {
                                        cache.update(p);
                                        if pos + i + 4 <= total {
                                            let h = hash_4_flat(&flat, pos + i);
                                            window.entry(h).or_default().push(pos + i);
                                        }
                                    }
                                    count += solid_len;
                                    step_done = true;
                                    break;
                                } else if solid_len >= 2 {
                                    emit_prefix_mode(&mut out, 0xA0 + (solid_len as u8 - 1), mode);
                                    if use_grayscale {
                                        out.write_u8(rgb[0]);
                                    } else {
                                        out.write_u8(rgb[0]);
                                        out.write_u8(rgb[1]);
                                        out.write_u8(rgb[2]);
                                    }
                                    for i in 0..solid_len {
                                        cache.update(p);
                                        if pos + i + 4 <= total {
                                            let h = hash_4_flat(&flat, pos + i);
                                            window.entry(h).or_default().push(pos + i);
                                        }
                                    }
                                    count += solid_len;
                                    step_done = true;
                                    break;
                                }
                            }
                            PipelineStep::LiteralRun => {
                                let mut run = 1usize;
                                while pos + run < total
                                    && run < if mode == PrefixMode::V20 { 8 } else { 15 }
                                    && flat[pos + run].to_le_bytes()[3] == current_alpha
                                {
                                    if cache.check(flat[pos + run].to_le_bytes()).is_some() {
                                        break;
                                    }
                                    run += 1;
                                }
                                if run >= 2 {
                                    let op_base = 0xC0;
                                    emit_prefix_mode(&mut out, op_base + (run as u8 - 1), mode);
                                    for i in 0..run {
                                        let lp = flat[pos + i].to_le_bytes();
                                        if use_grayscale {
                                            out.write_u8(lp[0]);
                                        } else {
                                            out.write_u8(lp[0]);
                                            out.write_u8(lp[1]);
                                            out.write_u8(lp[2]);
                                        }
                                        cache.update(lp);
                                        if pos + i + 4 <= total {
                                            let h = hash_4_flat(&flat, pos + i);
                                            window.entry(h).or_default().push(pos + i);
                                        }
                                    }
                                    count += run;
                                    step_done = true;
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            if step_done {
                break;
            }
        }

        if !step_done {
            if p[3] != current_alpha {
                emit_prefix_mode(&mut out, 0xFF, mode);
                out.write_u8(p[3]);
                current_alpha = p[3];
            }
            let op =
                if mode == PrefixMode::V21 || mode == PrefixMode::V22 || mode == PrefixMode::V20 {
                    0xC0
                } else {
                    0xD0
                };
            emit_prefix_mode(&mut out, op, mode);
            if use_grayscale {
                out.write_u8(rgb[0]);
            } else {
                out.write_u8(rgb[0]);
                out.write_u8(rgb[1]);
                out.write_u8(rgb[2]);
            }
            cache.update(p);
            if pos + 4 <= total {
                let h = hash_4_flat(&flat, pos);
                window.entry(h).or_default().push(pos);
            }
            count += 1;
        }
    }
    out.flush();
    if let Some(crc_pos) = v23_crc_pos {
        let payload_start = crc_pos + 4;
        let crc = crc32_ieee(&out.data[payload_start..]);
        out.data[crc_pos..payload_start].copy_from_slice(&crc.to_le_bytes());
    }
    Ok(out.data)
}

pub fn encode_csl_v22<F>(image: &CslImage, mut progress_cb: F) -> Result<Vec<u8>, CodecError>
where
    F: FnMut(usize),
{
    encode_csl_with_mode(
        image,
        |v| progress_cb(v),
        PrefixMode::V22,
        VERSION_V22,
        &PipelineConfig::default(),
        Traversal::Morton,
    )
}

pub fn encode_csl_v21<F>(image: &CslImage, mut progress_cb: F) -> Result<Vec<u8>, CodecError>
where
    F: FnMut(usize),
{
    encode_csl_with_mode(
        image,
        |v| progress_cb(v),
        PrefixMode::V21,
        VERSION_V21,
        &PipelineConfig::default(),
        Traversal::Morton,
    )
}

pub fn encode_csl_custom<F>(
    image: &CslImage,
    mut progress_cb: F,
    config: &PipelineConfig,
) -> Result<Vec<u8>, CodecError>
where
    F: FnMut(usize),
{
    encode_csl_with_mode(
        image,
        |v| progress_cb(v),
        PrefixMode::V21,
        VERSION_V21,
        config,
        Traversal::Morton,
    )
}

pub fn encode_csl<F>(image: &CslImage, mut progress_cb: F) -> Result<Vec<u8>, CodecError>
where
    F: FnMut(usize),
{
    encode_csl_with_mode(
        image,
        |v| progress_cb(v),
        PrefixMode::V20,
        VERSION,
        &PipelineConfig::default(),
        Traversal::Morton,
    )
}

pub fn encode_csl_v23<F>(image: &CslImage, mut progress_cb: F) -> Result<Vec<u8>, CodecError>
where
    F: FnMut(usize),
{
    // Try scanline traversal first (fast heuristic could be added later)
    let scanline = encode_csl_with_mode(
        image,
        |v| progress_cb(v),
        PrefixMode::V23,
        VERSION_V23,
        &PipelineConfig::default(),
        Traversal::Scanline,
    )?;

    // Try morton traversal
    let morton = encode_csl_with_mode(
        image,
        |v| progress_cb(v),
        PrefixMode::V23,
        VERSION_V23,
        &PipelineConfig::default(),
        Traversal::Morton,
    )?;

    if scanline.len() < morton.len() {
        Ok(scanline)
    } else {
        Ok(morton)
    }
}
