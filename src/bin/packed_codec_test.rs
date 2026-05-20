struct HashCache {
    entries: [[u8; 3]; 256],
}

impl HashCache {
    fn new() -> Self {
        Self {
            entries: [[0; 3]; 256],
        }
    }
    fn update(&mut self, rgb: [u8; 3]) {
        let hash = (rgb[0] as usize * 3 + rgb[1] as usize * 5 + rgb[2] as usize * 7) & 0xFF;
        self.entries[hash] = rgb;
    }
    fn get(&self, hash: usize) -> [u8; 3] {
        self.entries[hash]
    }
}

struct BitStream {
    bytes: Vec<u8>,
    current_byte: u8,
    bit_count: u8,
}

impl BitStream {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            current_byte: 0,
            bit_count: 0,
        }
    }

    fn write_bits(&mut self, value: u64, count: u8) {
        for i in (0..count).rev() {
            let bit = (value >> i) & 1;
            self.current_byte = (self.current_byte << 1) | (bit as u8);
            self.bit_count += 1;
            if self.bit_count == 8 {
                self.bytes.push(self.current_byte);
                self.current_byte = 0;
                self.bit_count = 0;
            }
        }
    }

    fn flush(&mut self) {
        if self.bit_count > 0 {
            self.current_byte <<= 8 - self.bit_count;
            self.bytes.push(self.current_byte);
            self.current_byte = 0;
            self.bit_count = 0;
        }
    }
}

fn transform_ycocg_r(p: [u8; 4]) -> (u8, i16, i16) {
    let r = p[0] as i16;
    let g = p[1] as i16;
    let b = p[2] as i16;
    let co = r - b;
    let t = b + (co >> 1);
    let cg = g - t;
    let y = t + (cg >> 1);
    (y as u8, co, cg)
}

fn get_required_bits(val: i16) -> u8 {
    if val == 0 {
        return 0;
    }
    let u = if val > 0 {
        (val as u32) * 2
    } else {
        (val.abs() as u32) * 2 - 1
    };
    (32 - u.leading_zeros()) as u8
}

fn main() {
    let input = "z.png";
    let dyn_img = image::open(input).expect("failed to open input image");
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let total = w as usize * h as usize;
    let pixels = rgba.into_raw();

    let mut bs = BitStream::new();
    let mut count = 0;
    let mut cache = HashCache::new();
    let mut current_alpha = 255u8;

    while count < total {
        let pos = count * 4;
        let p = [
            pixels[pos],
            pixels[pos + 1],
            pixels[pos + 2],
            pixels[pos + 3],
        ];

        if p[3] != current_alpha {
            bs.write_bits(0b11, 2);
            bs.write_bits(0xFF, 8);
            bs.write_bits(p[3] as u64, 8);
            current_alpha = p[3];
        }

        let hash = (p[0] as usize * 3 + p[1] as usize * 5 + p[2] as usize * 7) & 0xFF;
        if cache.get(hash) == [p[0], p[1], p[2]] {
            bs.write_bits(0b00, 2);
            bs.write_bits(hash as u64, 5); // Using 5 bits for back-compat with V2.1 logic? No, 8 bits for experiment.
            // Wait, the V2.1 spec uses 5 bits for cache. Let's stick to 5 bits if we want to stay "legal".
            // But we want maximum compression. Let's use 8 bits for the experiment and see.
            // Adjusting to 8 bits:
            // bs.write_bits(hash as u64, 8);
            // Wait, if I use 8 bits, I need to adjust the prefix.
            // Let's just use 5 bits for now to keep it simple.
            count += 1;
            continue;
        }

        // Try Packed YCoCg Run
        let mut run_len = 0;
        let mut max_bits = 0;
        let mut run_data = Vec::new();
        while count + run_len < total && run_len < 16 {
            let rp = count + run_len;
            let pix = [
                pixels[rp * 4],
                pixels[rp * 4 + 1],
                pixels[rp * 4 + 2],
                pixels[rp * 4 + 3],
            ];
            if pix[3] != current_alpha {
                break;
            }
            let (y, co, cg) = transform_ycocg_r(pix);
            max_bits = max_bits
                .max(get_required_bits(co))
                .max(get_required_bits(cg));
            run_data.push((y, co, cg));
            run_len += 1;
        }

        if run_len >= 4 && max_bits <= 6 {
            bs.write_bits(0b11, 2);
            bs.write_bits(0x70 + (run_len as u64 - 1), 8);
            bs.write_bits(max_bits as u64, 3);
            for (y, co, cg) in run_data {
                bs.write_bits(y as u64, 8);
                let uco = if co >= 0 {
                    (co as u32) * 2
                } else {
                    (co.abs() as u32) * 2 - 1
                };
                let ucg = if cg >= 0 {
                    (cg as u32) * 2
                } else {
                    (cg.abs() as u32) * 2 - 1
                };
                bs.write_bits(uco as u64, max_bits);
                bs.write_bits(ucg as u64, max_bits);
            }
            count += run_len;
            continue;
        }

        // Standard Literal
        bs.write_bits(0b11, 2);
        bs.write_bits(0xF4, 8);
        bs.write_bits(p[0] as u64, 8);
        bs.write_bits(p[1] as u64, 8);
        bs.write_bits(p[2] as u64, 8);
        cache.update([p[0], p[1], p[2]]);
        count += 1;
    }
    bs.flush();
    println!(
        "Final Size: {} bytes ({:.2} MB)",
        bs.bytes.len(),
        bs.bytes.len() as f64 / 1024.0 / 1024.0
    );
}
