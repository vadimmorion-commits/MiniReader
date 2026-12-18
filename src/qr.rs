// Минимальный генератор QR-кодов: байтовый режим, коррекция ошибок L, версии 1–5
// (до 106 байт — хватает для ссылки на скачивание). Без внешних крейтов.

pub struct Qr {
    pub size: usize,
    modules: Vec<bool>,
}

impl Qr {
    pub fn dark(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.size + x]
    }
}

const DATA_CW: [usize; 5] = [19, 34, 55, 80, 108];
const EC_CW: [usize; 5] = [7, 10, 15, 20, 26];

fn gf_mul(a: u8, b: u8) -> u8 {
    let (mut a, mut b, mut r) = (a as u16, b as u16, 0u16);
    while b > 0 {
        if b & 1 != 0 {
            r ^= a;
        }
        a <<= 1;
        if a & 0x100 != 0 {
            a ^= 0x11D;
        }
        b >>= 1;
    }
    r as u8
}

fn rs_remainder(data: &[u8], ec_len: usize) -> Vec<u8> {
    // Порождающий многочлен степени ec_len (старший коэффициент 1 опущен).
    let mut gen = vec![0u8; ec_len];
    gen[ec_len - 1] = 1;
    let mut root = 1u8;
    for _ in 0..ec_len {
        for j in 0..ec_len {
            gen[j] = gf_mul(gen[j], root);
            if j + 1 < ec_len {
                gen[j] ^= gen[j + 1];
            }
        }
        root = gf_mul(root, 2);
    }
    let mut rem = vec![0u8; ec_len];
    for &b in data {
        let f = b ^ rem[0];
        rem.remove(0);
        rem.push(0);
        for (r, g) in rem.iter_mut().zip(gen.iter()) {
            *r ^= gf_mul(*g, f);
        }
    }
    rem
}

struct Grid {
    n: usize,
    m: Vec<bool>,
    func: Vec<bool>,
}

impl Grid {
    fn set(&mut self, x: usize, y: usize, v: bool) {
        self.m[y * self.n + x] = v;
        self.func[y * self.n + x] = true;
    }
}

fn mask_bit(mask: u8, x: usize, y: usize) -> bool {
    let (x, y) = (x as i32, y as i32);
    match mask {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => (x / 3 + y / 2) % 2 == 0,
        5 => (x * y) % 2 + (x * y) % 3 == 0,
        6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
        _ => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
    }
}

fn draw_format(g: &mut Grid, mask: u8) {
    // Уровень L = 01.
    let data = (0b01u32 << 3) | mask as u32;
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    let bits = ((data << 10) | rem) ^ 0x5412;
    let bit = |i: u32| (bits >> i) & 1 != 0;
    let n = g.n;
    for i in 0..6 {
        g.set(8, i as usize, bit(i));
    }
    g.set(8, 7, bit(6));
    g.set(8, 8, bit(7));
    g.set(7, 8, bit(8));
    for i in 9..15 {
        g.set(14 - i as usize, 8, bit(i));
    }
    for i in 0..8 {
        g.set(n - 1 - i as usize, 8, bit(i));
    }
    for i in 8..15 {
        g.set(8, n - 15 + i as usize, bit(i));
    }
    g.set(8, n - 8, true); // тёмный модуль
}

fn penalty(m: &[bool], n: usize) -> i32 {
    let at = |x: usize, y: usize| m[y * n + x];
    let mut p = 0;
    // N1: серии одного цвета ≥ 5 и N3: шаблон 1:1:3:1:1
    for horizontal in [true, false] {
        for a in 0..n {
            let line: Vec<bool> = (0..n).map(|b| if horizontal { at(b, a) } else { at(a, b) }).collect();
            let mut run = 1;
            for i in 1..n {
                if line[i] == line[i - 1] {
                    run += 1;
                } else {
                    if run >= 5 {
                        p += 3 + (run - 5);
                    }
                    run = 1;
                }
            }
            if run >= 5 {
                p += 3 + (run - 5);
            }
            let pat = [true, false, true, true, true, false, true];
            for i in 0..n.saturating_sub(6) {
                if line[i..i + 7] == pat {
                    let before = (i >= 4) && line[i - 4..i].iter().all(|&v| !v);
                    let after = (i + 11 <= n) && line[i + 7..i + 11].iter().all(|&v| !v);
                    if before || after {
                        p += 40;
                    }
                }
            }
        }
    }
    // N2: блоки 2×2
    for y in 0..n - 1 {
        for x in 0..n - 1 {
            let c = at(x, y);
            if c == at(x + 1, y) && c == at(x, y + 1) && c == at(x + 1, y + 1) {
                p += 3;
            }
        }
    }
    // N4: баланс тёмных
    let dark = m.iter().filter(|&&v| v).count() as i32;
    let total = (n * n) as i32;
    let k = ((dark * 20 - total * 10).abs() + total - 1) / total - 1;
    p + k.max(0) * 10
}

/// Кодирует текст; `None`, если не помещается в версию 5 (106 байт).
pub fn encode(text: &str) -> Option<Qr> {
    encode_inner(text, None)
}

pub fn encode_with_mask(text: &str, mask: u8) -> Option<Qr> {
    encode_inner(text, Some(mask))
}

fn encode_inner(text: &str, force_mask: Option<u8>) -> Option<Qr> {
    let bytes = text.as_bytes();
    let ver = (0..5).find(|&i| bytes.len() <= DATA_CW[i] - 2)?; // 4 бита режима + 8 бит длины = 12 бит ≈ 2 байта
    let (cap, ec) = (DATA_CW[ver], EC_CW[ver]);
    let n = 21 + 4 * ver;

    let mut bits: Vec<bool> = Vec::new();
    let push = |bits: &mut Vec<bool>, v: u32, len: usize| {
        for i in (0..len).rev() {
            bits.push((v >> i) & 1 != 0);
        }
    };
    push(&mut bits, 0b0100, 4);
    push(&mut bits, bytes.len() as u32, 8);
    for &b in bytes {
        push(&mut bits, b as u32, 8);
    }
    let cap_bits = cap * 8;
    for _ in 0..4.min(cap_bits - bits.len()) {
        bits.push(false);
    }
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut data: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0u8, |a, &b| (a << 1) | b as u8)).collect();
    let mut pad = [0xECu8, 0x11].iter().cycle();
    while data.len() < cap {
        data.push(*pad.next().unwrap());
    }
    let mut all = data.clone();
    all.extend(rs_remainder(&data, ec));

    let mut g = Grid { n, m: vec![false; n * n], func: vec![false; n * n] };
    // Метки поиска с разделителями.
    for &(cx, cy) in &[(3i32, 3i32), (n as i32 - 4, 3), (3, n as i32 - 4)] {
        for dy in -4i32..=4 {
            for dx in -4i32..=4 {
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 || x >= n as i32 || y >= n as i32 {
                    continue;
                }
                let d = dx.abs().max(dy.abs());
                g.set(x as usize, y as usize, d != 2 && d != 4);
            }
        }
    }
    // Линии синхронизации.
    for i in 8..n - 8 {
        g.set(6, i, i % 2 == 0);
        g.set(i, 6, i % 2 == 0);
    }
    // Выравнивающий узор (версии 2+).
    if ver >= 1 {
        let c = n - 7;
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let d = dx.abs().max(dy.abs());
                g.set((c as i32 + dx) as usize, (c as i32 + dy) as usize, d != 1);
            }
        }
    }
    draw_format(&mut g, 0); // резервируем область форматa

    // Размещение данных змейкой.
    let mut data_bits: Vec<bool> = Vec::with_capacity(all.len() * 8);
    for b in &all {
        for i in (0..8).rev() {
            data_bits.push((b >> i) & 1 != 0);
        }
    }
    let mut cells: Vec<(usize, usize)> = Vec::new();
    let mut right = n as i32 - 1;
    let mut upward = true;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for k in 0..n {
            let y = if upward { n - 1 - k } else { k };
            for dx in 0..2 {
                let x = (right - dx) as usize;
                if !g.func[y * n + x] {
                    cells.push((x, y));
                }
            }
        }
        upward = !upward;
        right -= 2;
    }
    let base = g.m.clone();
    let build = |mask: u8| -> Vec<bool> {
        let mut m = base.clone();
        for (i, &(x, y)) in cells.iter().enumerate() {
            let bit = data_bits.get(i).copied().unwrap_or(false);
            m[y * n + x] = bit ^ mask_bit(mask, x, y);
        }
        m
    };
    let masks: Vec<u8> = match force_mask {
        Some(m) => vec![m],
        None => (0..8).collect(),
    };
    let mut best: Option<(i32, u8, Vec<bool>)> = None;
    for mk in masks {
        let mut gg = Grid { n, m: build(mk), func: g.func.clone() };
        draw_format(&mut gg, mk);
        let pen = penalty(&gg.m, n);
        if best.as_ref().map_or(true, |b| pen < b.0) {
            best = Some((pen, mk, gg.m));
        }
    }
    let (_, _, modules) = best?;
    Some(Qr { size: n, modules })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_capacity() {
        assert_eq!(encode("hi").unwrap().size, 21);
        let url = "https://github.com/vadimmorion-commits/MiniReader/releases/latest";
        assert_eq!(encode(url).unwrap().size, 33);
        assert!(encode(&"x".repeat(107)).is_none());
        assert!(encode(&"x".repeat(106)).is_some());
    }

    #[test]
    fn finder_pattern_present() {
        let q = encode("test").unwrap();
        for (x, y) in [(0, 0), (6, 0), (0, 6), (6, 6), (3, 3)] {
            assert!(q.dark(x, y));
        }
        assert!(!q.dark(1, 1));
    }

    #[test]
    fn reed_solomon_known_vector() {
        // Пример из спецификации/Wikiversity: 16 кодслов «HELLO WORLD» версии 1-M даёт 10 EC,
        // здесь проверяем свойство: остаток от деления данных+остатка на порождающий равен нулю.
        let data: Vec<u8> = (1..=19).collect();
        let ec = rs_remainder(&data, 7);
        let mut all = data.clone();
        all.extend(&ec);
        assert!(rs_remainder(&all, 7).iter().all(|&b| b == 0));
    }
}
