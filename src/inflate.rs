// Чистый DEFLATE (RFC 1951) без zlib-заголовка: stored/fixed/dynamic Huffman.

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_cnt: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader { data, pos: 0, bit_buf: 0, bit_cnt: 0 }
    }

    fn read_bit(&mut self) -> Result<u32, String> {
        if self.bit_cnt == 0 {
            if self.pos >= self.data.len() {
                return Err("Не удалось распаковать данные DEFLATE: неожиданный конец данных".into());
            }
            self.bit_buf = self.data[self.pos] as u32;
            self.pos += 1;
            self.bit_cnt = 8;
        }
        let bit = self.bit_buf & 1;
        self.bit_buf >>= 1;
        self.bit_cnt -= 1;
        Ok(bit)
    }

    fn read_bits(&mut self, n: u32) -> Result<u32, String> {
        let mut val = 0u32;
        for i in 0..n {
            val |= self.read_bit()? << i;
        }
        Ok(val)
    }

    fn align_byte(&mut self) {
        self.bit_cnt = 0;
        self.bit_buf = 0;
    }

    fn read_u16_aligned(&mut self) -> Result<u16, String> {
        if self.pos + 2 > self.data.len() {
            return Err("Не удалось распаковать данные DEFLATE: неожиданный конец данных".into());
        }
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    fn read_bytes_aligned(&mut self, len: usize, out: &mut Vec<u8>) -> Result<(), String> {
        if self.pos + len > self.data.len() {
            return Err("Не удалось распаковать данные DEFLATE: неожиданный конец данных".into());
        }
        out.extend_from_slice(&self.data[self.pos..self.pos + len]);
        self.pos += len;
        Ok(())
    }
}

struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize > 15 {
                return Err("Не удалось распаковать данные DEFLATE: некорректная таблица Хаффмана".into());
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for bits in 1..=15 {
            offsets[bits] = total;
            total = total.saturating_add(counts[bits]);
        }
        let mut symbols = vec![0u16; total as usize];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offsets[l as usize] as usize;
                if idx >= symbols.len() {
                    return Err("Не удалось распаковать данные DEFLATE: некорректная таблица Хаффмана".into());
                }
                symbols[idx] = sym as u16;
                offsets[l as usize] += 1;
            }
        }
        Ok(Huffman { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader) -> Result<u16, String> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=15 {
            code |= br.read_bit()? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                let idx = (index + (code - first)) as usize;
                if idx >= self.symbols.len() {
                    return Err("Не удалось распаковать данные DEFLATE: некорректный код Хаффмана".into());
                }
                return Ok(self.symbols[idx]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("Не удалось распаковать данные DEFLATE: некорректный код Хаффмана".into())
    }
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

fn fixed_tables() -> Result<(Huffman, Huffman), String> {
    let mut lit_lengths = vec![0u8; 288];
    for i in 0..144 {
        lit_lengths[i] = 8;
    }
    for i in 144..256 {
        lit_lengths[i] = 9;
    }
    for i in 256..280 {
        lit_lengths[i] = 7;
    }
    for i in 280..288 {
        lit_lengths[i] = 8;
    }
    let dist_lengths = vec![5u8; 32];
    Ok((
        Huffman::from_lengths(&lit_lengths)?,
        Huffman::from_lengths(&dist_lengths)?,
    ))
}

fn decode_block(
    br: &mut BitReader,
    lit: &Huffman,
    dist: &Huffman,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    loop {
        let sym = lit.decode(br)?;
        if sym < 256 {
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let len_idx = (sym - 257) as usize;
            if len_idx >= LEN_BASE.len() {
                return Err("Не удалось распаковать данные DEFLATE: некорректная длина".into());
            }
            let length =
                LEN_BASE[len_idx] as usize + br.read_bits(LEN_EXTRA[len_idx] as u32)? as usize;
            let dsym = dist.decode(br)? as usize;
            if dsym >= DIST_BASE.len() {
                return Err("Не удалось распаковать данные DEFLATE: некорректное расстояние".into());
            }
            let distance =
                DIST_BASE[dsym] as usize + br.read_bits(DIST_EXTRA[dsym] as u32)? as usize;
            if distance == 0 || distance > out.len() {
                return Err("Не удалось распаковать данные DEFLATE: ссылка за пределы данных".into());
            }
            for _ in 0..length {
                let b = out[out.len() - distance];
                out.push(b);
            }
        }
    }
}

const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

pub fn inflate_raw(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut br = BitReader::new(data);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let bfinal = br.read_bit()?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.read_u16_aligned()?;
                let nlen = br.read_u16_aligned()?;
                if len != !nlen {
                    return Err("Не удалось распаковать данные DEFLATE: повреждён несжатый блок".into());
                }
                br.read_bytes_aligned(len as usize, &mut out)?;
            }
            1 => {
                let (lit, dist) = fixed_tables()?;
                decode_block(&mut br, &lit, &dist, &mut out)?;
            }
            2 => {
                let hlit = br.read_bits(5)? as usize + 257;
                let hdist = br.read_bits(5)? as usize + 1;
                let hclen = br.read_bits(4)? as usize + 4;
                let mut cl_lengths = [0u8; 19];
                for i in 0..hclen {
                    cl_lengths[CL_ORDER[i]] = br.read_bits(3)? as u8;
                }
                let cl = Huffman::from_lengths(&cl_lengths)?;
                let total = hlit + hdist;
                let mut lengths = Vec::with_capacity(total);
                while lengths.len() < total {
                    let sym = cl.decode(&mut br)?;
                    match sym {
                        0..=15 => lengths.push(sym as u8),
                        16 => {
                            if lengths.is_empty() {
                                return Err("Не удалось распаковать данные DEFLATE: некорректный повтор длины".into());
                            }
                            let prev = *lengths.last().unwrap();
                            let repeat = br.read_bits(2)? as usize + 3;
                            for _ in 0..repeat {
                                if lengths.len() >= total {
                                    break;
                                }
                                lengths.push(prev);
                            }
                        }
                        17 => {
                            let repeat = br.read_bits(3)? as usize + 3;
                            for _ in 0..repeat {
                                if lengths.len() >= total {
                                    break;
                                }
                                lengths.push(0);
                            }
                        }
                        18 => {
                            let repeat = br.read_bits(7)? as usize + 11;
                            for _ in 0..repeat {
                                if lengths.len() >= total {
                                    break;
                                }
                                lengths.push(0);
                            }
                        }
                        _ => {
                            return Err("Не удалось распаковать данные DEFLATE: некорректный код длины".into());
                        }
                    }
                }
                lengths.truncate(total);
                let lit = Huffman::from_lengths(&lengths[..hlit])?;
                let dist = Huffman::from_lengths(&lengths[hlit..])?;
                decode_block(&mut br, &lit, &dist, &mut out)?;
            }
            _ => {
                return Err("Не удалось распаковать данные DEFLATE: неизвестный тип блока".into());
            }
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok(out)
}
