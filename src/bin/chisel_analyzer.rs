use chisel::codec::{CodecError, VERSION_V21, VERSION_V22};
use std::collections::HashMap;
use std::fs;

// Copy BitReader logic from codec.rs since it's private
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
    fn read_bits(&mut self, n: u8) -> Result<(u64, u32), CodecError> {
        let mut res = 0u64;
        let mut bits_read = 0;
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
            bits_read += 1;
        }
        Ok((res, bits_read))
    }
    fn read_u8(&mut self) -> Result<(u8, u32), CodecError> {
        self.read_bits(8).map(|(v, b)| (v as u8, b))
    }
    fn read_u16_le(&mut self) -> Result<(u16, u32), CodecError> {
        let (lo, b1) = self.read_u8()?;
        let (hi, b2) = self.read_u8()?;
        Ok((u16::from_le_bytes([lo, hi]), b1 + b2))
    }
}

fn elias_gamma_read(reader: &mut BitReader) -> Result<(u32, u32), CodecError> {
    let mut l = 0;
    let mut bits = 0;
    loop {
        let (bit, b) = reader.read_bits(1)?;
        bits += b;
        if bit == 1 {
            break;
        }
        l += 1;
        if l >= 32 {
            return Err(CodecError::Generic);
        }
    }
    let mut val = 1u32 << l;
    for i in (0..l).rev() {
        let (bit, b) = reader.read_bits(1)?;
        bits += b;
        if bit == 1 {
            val |= 1 << i;
        }
    }
    Ok((val - 1, bits))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PrefixMode {
    V20,
    V21,
    V22,
}

fn read_opcode_with_bits(
    cursor: &mut BitReader<'_>,
    mode: PrefixMode,
) -> Result<(u8, u32), CodecError> {
    let mut bits = 0;
    if mode == PrefixMode::V21 || mode == PrefixMode::V22 {
        if cursor.read_bits(1)?.0 == 0 {
            return Ok((0xED, 1)); // 0
        }
        if cursor.read_bits(1)?.0 == 0 {
            let (v, b) = cursor.read_bits(6)?;
            return Ok((0x40 + v as u8, 2 + b)); // 10 + 6 = 8
        }
        if cursor.read_bits(1)?.0 == 0 {
            return Ok((0xC0, 3)); // 110
        }
        if cursor.read_bits(1)?.0 == 0 {
            let (v, b) = cursor.read_bits(4)?;
            return Ok((0xC1 + v as u8, 4 + b)); // 1110 + 4 = 8
        }
        if cursor.read_bits(1)?.0 == 0 {
            let (v, b) = cursor.read_bits(5)?;
            return Ok((0xA0 + v as u8, 5 + b)); // 11110 + 5 = 10
        }
        if cursor.read_bits(1)?.0 == 0 {
            return Ok((0xF1, 6)); // 111110
        }
        if cursor.read_bits(1)?.0 == 0 {
            return Ok((0xF2, 7)); // 1111110
        }
        if cursor.read_bits(1)?.0 == 0 {
            return Ok((0xF5, 8)); // 11111110
        }
        let (v, b) = cursor.read_bits(8)?;
        return Ok((v as u8, 8 + b)); // 11111111 + 8 = 16
    }

    let (prefix, b) = cursor.read_bits(1)?;
    bits += b;
    if prefix == 0 {
        Ok((0xED, bits))
    } else {
        let (prefix2, b) = cursor.read_bits(1)?;
        bits += b;
        if prefix2 == 0 {
            let (v, b2) = cursor.read_bits(4)?;
            Ok((0xC0 + v as u8, bits + b2))
        } else {
            let (prefix3, b) = cursor.read_bits(1)?;
            bits += b;
            if prefix3 == 0 {
                let (v, b2) = cursor.read_bits(5)?;
                Ok((0x80 + v as u8, bits + b2))
            } else {
                let (prefix4, b) = cursor.read_bits(1)?;
                bits += b;
                if prefix4 == 0 {
                    let (v, b2) = cursor.read_bits(5)?;
                    Ok((0xA0 + v as u8, bits + b2))
                } else {
                    let (v, b2) = cursor.read_bits(8)?;
                    Ok((v as u8, bits + b2))
                }
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        println!("Usage: chisel_analyzer <file.csl>");
        return Ok(());
    }
    let data = fs::read(&args[1])?;
    let mut cursor = BitReader::new(&data, 0);
    let mut magic = [0u8; 3];
    magic[0] = cursor.read_u8()?.0;
    magic[1] = cursor.read_u8()?.0;
    magic[2] = cursor.read_u8()?.0;
    if &magic != b"CSL" {
        panic!("Invalid magic");
    }
    let version = cursor.read_u8()?.0;
    let width = cursor.read_u16_le()?.0;
    let height = cursor.read_u16_le()?.0;
    println!("── Header Info ──────────────────────────────────────────────");
    println!("  Magic      : CSL");
    println!("  Version    : 0x{:02X}", version);
    println!("  Dimensions : {} x {}", width, height);

    let mode = if version == VERSION_V22 {
        PrefixMode::V22
    } else if version == VERSION_V21 {
        PrefixMode::V21
    } else {
        PrefixMode::V20
    };
    let use_grayscale = if version == VERSION_V21 || version == VERSION_V22 {
        cursor.read_bits(1)?.0 == 1
    } else {
        false
    };

    let total_pixels = width as usize * height as usize;
    let mut pixels_done = 0;

    let mut opcode_counts = HashMap::new();
    let mut opcode_bits = HashMap::new();

    while pixels_done < total_pixels {
        let _bit_pos = cursor.pos * 8 - cursor.bit_count as usize;
        let (opcode, bits) = read_opcode_with_bits(&mut cursor, mode)?;
        // println!("Pos: {}, Opcode: {:02X}, Bits: {}, Done: {}/{}", bit_pos, opcode, bits, pixels_done, total_pixels);
        let mut total_op_bits = bits;

        match opcode {
            0xFF => {
                let (_, b) = cursor.read_u8()?;
                total_op_bits += b;
                *opcode_counts.entry("AlphaUpdate".to_string()).or_insert(0) += 1;
                *opcode_bits.entry("AlphaUpdate".to_string()).or_insert(0) += total_op_bits;
            }
            0x40..=0x7F => {
                pixels_done += 1;
                *opcode_counts.entry("CacheHit".to_string()).or_insert(0) += 1;
                *opcode_bits.entry("CacheHit".to_string()).or_insert(0) += total_op_bits;
            }
            0xA0..=0xBF => {
                let len = (opcode - 0xA0) as usize + 1;
                if use_grayscale {
                    let (_, b) = cursor.read_u8()?;
                    total_op_bits += b;
                } else {
                    let (_, b1) = cursor.read_u8()?;
                    let (_, b2) = cursor.read_u8()?;
                    let (_, b3) = cursor.read_u8()?;
                    total_op_bits += b1 + b2 + b3;
                }
                pixels_done += len;
                *opcode_counts.entry("SolidRun".to_string()).or_insert(0) += 1;
                *opcode_bits.entry("SolidRun".to_string()).or_insert(0) += total_op_bits;
            }
            0xED => {
                let (_, b1) = elias_gamma_read(&mut cursor)?;
                let (_, b2) = elias_gamma_read(&mut cursor)?;
                let (_, b3) = elias_gamma_read(&mut cursor)?;
                total_op_bits += b1 + b2 + b3;
                if mode == PrefixMode::V22 {
                    let (flag, b4) = cursor.read_bits(1)?;
                    total_op_bits += b4;
                    if flag == 1 {
                        let (_, b5) = elias_gamma_read(&mut cursor)?;
                        total_op_bits += b5;
                    }
                }
                pixels_done += 1;
                *opcode_counts.entry("PaethDelta".to_string()).or_insert(0) += 1;
                *opcode_bits.entry("PaethDelta".to_string()).or_insert(0) += total_op_bits;
            }
            0xC8..=0xCF if mode == PrefixMode::V20 => {
                let len = (opcode - 0xC8) as usize + 1;
                for _ in 0..len {
                    let (_, b1) = cursor.read_u8()?;
                    let (_, b2) = cursor.read_u8()?;
                    let (_, b3) = cursor.read_u8()?;
                    let (_, b4) = cursor.read_u8()?;
                    total_op_bits += b1 + b2 + b3 + b4;
                }
                pixels_done += len;
                *opcode_counts
                    .entry("LiteralRGBARun".to_string())
                    .or_insert(0) += 1;
                *opcode_bits.entry("LiteralRGBARun".to_string()).or_insert(0) += total_op_bits;
            }
            0xC0..=0xC7 if mode == PrefixMode::V20 => {
                let len = (opcode - 0xC0) as usize + 1;
                for _ in 0..len {
                    let (_, b1) = cursor.read_u8()?;
                    let (_, b2) = cursor.read_u8()?;
                    let (_, b3) = cursor.read_u8()?;
                    total_op_bits += b1 + b2 + b3;
                }
                pixels_done += len;
                *opcode_counts
                    .entry("LiteralRGBRun".to_string())
                    .or_insert(0) += 1;
                *opcode_bits.entry("LiteralRGBRun".to_string()).or_insert(0) += total_op_bits;
            }
            0xC0..=0xDF => {
                let base = if opcode >= 0xD0 { 0xD0 } else { 0xC0 };
                let len = (opcode - base) as usize + 1;
                for _ in 0..len {
                    if use_grayscale {
                        let (_, b) = cursor.read_u8()?;
                        total_op_bits += b;
                    } else {
                        let (_, b1) = cursor.read_u8()?;
                        let (_, b2) = cursor.read_u8()?;
                        let (_, b3) = cursor.read_u8()?;
                        total_op_bits += b1 + b2 + b3;
                    }
                }
                pixels_done += len;
                *opcode_counts
                    .entry("LiteralRGBRun".to_string())
                    .or_insert(0) += 1;
                *opcode_bits.entry("LiteralRGBRun".to_string()).or_insert(0) += total_op_bits;
            }
            0xE4..=0xEB => {
                let len = (opcode - 0xE4) as usize + 1;
                for _ in 0..len {
                    let (_, b1) = cursor.read_u8()?;
                    let (_, b2) = cursor.read_u8()?;
                    let (_, b3) = cursor.read_u8()?;
                    let (_, b4) = cursor.read_u8()?;
                    total_op_bits += b1 + b2 + b3 + b4;
                }
                pixels_done += len;
                *opcode_counts
                    .entry("LiteralRGBARun".to_string())
                    .or_insert(0) += 1;
                *opcode_bits.entry("LiteralRGBARun".to_string()).or_insert(0) += total_op_bits;
            }
            0xF3 => {
                let (_, b1) = elias_gamma_read(&mut cursor)?;
                let (len, b2) = elias_gamma_read(&mut cursor)?;
                total_op_bits += b1 + b2;
                pixels_done += len as usize;
                *opcode_counts.entry("LZ77".to_string()).or_insert(0) += 1;
                *opcode_bits.entry("LZ77".to_string()).or_insert(0) += total_op_bits;
            }
            0xF1 => {
                let (len, b) = elias_gamma_read(&mut cursor)?;
                total_op_bits += b;
                pixels_done += len as usize;
                *opcode_counts.entry("RepeatRun".to_string()).or_insert(0) += 1;
                *opcode_bits.entry("RepeatRun".to_string()).or_insert(0) += total_op_bits;
            }
            // Handle new transparent opcodes
            0xF2 => {
                let (len, b) = elias_gamma_read(&mut cursor)?;
                total_op_bits += b;
                pixels_done += len as usize;
                *opcode_counts
                    .entry("TransparentRun".to_string())
                    .or_insert(0) += 1;
                *opcode_bits.entry("TransparentRun".to_string()).or_insert(0) += total_op_bits;
            }
            0xF5 => {
                let (width, b1) = elias_gamma_read(&mut cursor)?;
                let (height, b2) = elias_gamma_read(&mut cursor)?;
                total_op_bits += b1 + b2;
                pixels_done += (width * height) as usize;
                *opcode_counts
                    .entry("TransparentRectangle".to_string())
                    .or_insert(0) += 1;
                *opcode_bits
                    .entry("TransparentRectangle".to_string())
                    .or_insert(0) += total_op_bits;
            }
            0xF0 => {
                if use_grayscale {
                    let (_, b) = cursor.read_u8()?;
                    total_op_bits += b;
                } else {
                    let (_, b1) = cursor.read_u8()?;
                    let (_, b2) = cursor.read_u8()?;
                    let (_, b3) = cursor.read_u8()?;
                    total_op_bits += b1 + b2 + b3;
                }
                let (len, b4) = elias_gamma_read(&mut cursor)?;
                total_op_bits += b4;
                pixels_done += len as usize;
                *opcode_counts.entry("LongSolidRun".to_string()).or_insert(0) += 1;
                *opcode_bits.entry("LongSolidRun".to_string()).or_insert(0) += total_op_bits;
            }
            _ => {
                let bit_pos = cursor.pos * 8 - cursor.bit_count as usize;
                panic!("Unknown opcode {:02X} at bit {}", opcode, bit_pos);
            }
        }
    }

    println!("\n── Opcode Analysis ──────────────────────────────────────────");
    let mut sorted: Vec<_> = opcode_bits.iter().collect();
    sorted.sort_by_key(|&(_, bits)| std::cmp::Reverse(*bits));

    let total_bits: u32 = opcode_bits.values().sum();

    for (name, bits) in sorted {
        let count = opcode_counts[name];
        println!(
            "  {:<15}: {:>8} occurrences, {:>10} bits ({:>5.2}%)",
            name,
            count,
            bits,
            (*bits as f64 / total_bits as f64) * 100.0
        );
    }
    println!(
        "Total bitstream size (excluding header): {} bits",
        total_bits
    );

    Ok(())
}
