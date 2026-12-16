// Декодирование байтов в текст с эвристиками для русских библиотек:
// BOM → UTF-8 → объявленная в XML/HTML кодировка → windows-1251 / cp866.

pub fn strip_control_chars(s: &str) -> String {
    s.chars()
        .filter(|c| {
            let u = *c as u32;
            !((0x00..=0x08).contains(&u)
                || u == 0x0b
                || u == 0x0c
                || (0x0e..=0x1f).contains(&u)
                || u == 0xfffe
                || u == 0xffff)
        })
        .collect()
}

const CP1251_HIGH: [char; 128] = [
    '\u{0402}', '\u{0403}', '\u{201a}', '\u{0453}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{20ac}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040a}', '\u{040c}', '\u{040b}', '\u{040f}',
    '\u{0452}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{fffd}', '\u{2122}', '\u{0459}', '\u{203a}', '\u{045a}', '\u{045c}', '\u{045b}', '\u{045f}',
    '\u{00a0}', '\u{040e}', '\u{045e}', '\u{0408}', '\u{00a4}', '\u{0490}', '\u{00a6}', '\u{00a7}',
    '\u{0401}', '\u{00a9}', '\u{0404}', '\u{00ab}', '\u{00ac}', '\u{00ad}', '\u{00ae}', '\u{0407}',
    '\u{00b0}', '\u{00b1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00b5}', '\u{00b6}', '\u{00b7}',
    '\u{0451}', '\u{2116}', '\u{0454}', '\u{00bb}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
    '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
    '\u{0418}', '\u{0419}', '\u{041a}', '\u{041b}', '\u{041c}', '\u{041d}', '\u{041e}', '\u{041f}',
    '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
    '\u{0428}', '\u{0429}', '\u{042a}', '\u{042b}', '\u{042c}', '\u{042d}', '\u{042e}', '\u{042f}',
    '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
    '\u{0438}', '\u{0439}', '\u{043a}', '\u{043b}', '\u{043c}', '\u{043d}', '\u{043e}', '\u{043f}',
    '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
    '\u{0448}', '\u{0449}', '\u{044a}', '\u{044b}', '\u{044c}', '\u{044d}', '\u{044e}', '\u{044f}',
];

const CP866_HIGH: [char; 128] = [
    '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
    '\u{0418}', '\u{0419}', '\u{041a}', '\u{041b}', '\u{041c}', '\u{041d}', '\u{041e}', '\u{041f}',
    '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
    '\u{0428}', '\u{0429}', '\u{042a}', '\u{042b}', '\u{042c}', '\u{042d}', '\u{042e}', '\u{042f}',
    '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
    '\u{0438}', '\u{0439}', '\u{043a}', '\u{043b}', '\u{043c}', '\u{043d}', '\u{043e}', '\u{043f}',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2502}', '\u{2524}', '\u{2561}', '\u{2562}', '\u{2556}',
    '\u{2555}', '\u{2563}', '\u{2551}', '\u{2557}', '\u{255d}', '\u{255c}', '\u{255b}', '\u{2510}',
    '\u{2514}', '\u{2534}', '\u{252c}', '\u{251c}', '\u{2500}', '\u{253c}', '\u{255e}', '\u{255f}',
    '\u{255a}', '\u{2554}', '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256c}', '\u{2567}',
    '\u{2568}', '\u{2564}', '\u{2565}', '\u{2559}', '\u{2558}', '\u{2552}', '\u{2553}', '\u{256b}',
    '\u{256a}', '\u{2518}', '\u{250c}', '\u{2588}', '\u{2584}', '\u{258c}', '\u{2590}', '\u{2580}',
    '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
    '\u{0448}', '\u{0449}', '\u{044a}', '\u{044b}', '\u{044c}', '\u{044d}', '\u{044e}', '\u{044f}',
    '\u{0401}', '\u{0451}', '\u{0404}', '\u{0454}', '\u{0407}', '\u{0457}', '\u{040e}', '\u{045e}',
    '\u{00b0}', '\u{2219}', '\u{00b7}', '\u{221a}', '\u{2116}', '\u{00a4}', '\u{25a0}', '\u{00a0}',
];

const KOI8R_HIGH: [char; 128] = [
    '\u{2500}', '\u{2502}', '\u{250c}', '\u{2510}', '\u{2514}', '\u{2518}', '\u{251c}', '\u{2524}',
    '\u{252c}', '\u{2534}', '\u{253c}', '\u{2580}', '\u{2584}', '\u{2588}', '\u{258c}', '\u{2590}',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2320}', '\u{25a0}', '\u{2219}', '\u{221a}', '\u{2248}',
    '\u{2264}', '\u{2265}', '\u{00a0}', '\u{2321}', '\u{00b0}', '\u{00b2}', '\u{00b7}', '\u{00f7}',
    '\u{2550}', '\u{2551}', '\u{2552}', '\u{0451}', '\u{2553}', '\u{2554}', '\u{2555}', '\u{2556}',
    '\u{2557}', '\u{2558}', '\u{2559}', '\u{255a}', '\u{255b}', '\u{255c}', '\u{255d}', '\u{255e}',
    '\u{255f}', '\u{2560}', '\u{2561}', '\u{0401}', '\u{2562}', '\u{2563}', '\u{2564}', '\u{2565}',
    '\u{2566}', '\u{2567}', '\u{2568}', '\u{2569}', '\u{256a}', '\u{256b}', '\u{256c}', '\u{00a9}',
    '\u{044e}', '\u{0430}', '\u{0431}', '\u{0446}', '\u{0434}', '\u{0435}', '\u{0444}', '\u{0433}',
    '\u{0445}', '\u{0438}', '\u{0439}', '\u{043a}', '\u{043b}', '\u{043c}', '\u{043d}', '\u{043e}',
    '\u{043f}', '\u{044f}', '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0436}', '\u{0432}',
    '\u{044c}', '\u{044b}', '\u{0437}', '\u{0448}', '\u{044d}', '\u{0449}', '\u{0447}', '\u{044a}',
    '\u{042e}', '\u{0410}', '\u{0411}', '\u{0426}', '\u{0414}', '\u{0415}', '\u{0424}', '\u{0413}',
    '\u{0425}', '\u{0418}', '\u{0419}', '\u{041a}', '\u{041b}', '\u{041c}', '\u{041d}', '\u{041e}',
    '\u{041f}', '\u{042f}', '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0416}', '\u{0412}',
    '\u{042c}', '\u{042b}', '\u{0417}', '\u{0428}', '\u{042d}', '\u{0429}', '\u{0427}', '\u{042a}',
];

fn decode_table(bytes: &[u8], table: &[char; 128]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(table[(b - 0x80) as usize]);
        }
    }
    out
}

fn decode_cp1251(bytes: &[u8]) -> String {
    decode_table(bytes, &CP1251_HIGH)
}

fn decode_cp866(bytes: &[u8]) -> String {
    decode_table(bytes, &CP866_HIGH)
}

fn decode_koi8r(bytes: &[u8]) -> String {
    decode_table(bytes, &KOI8R_HIGH)
}

fn decode_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let u = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        i += 2;
        if (0xd800..=0xdbff).contains(&u) && i + 1 < bytes.len() {
            let lo = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
            if (0xdc00..=0xdfff).contains(&lo) {
                i += 2;
                let cp = 0x10000 + (((u as u32) - 0xd800) << 10) + ((lo as u32) - 0xdc00);
                out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                continue;
            }
        }
        out.push(char::from_u32(u as u32).unwrap_or('\u{fffd}'));
    }
    if i < bytes.len() {
        out.push('\u{fffd}');
    }
    out
}

fn decode_utf16be(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let u = u16::from_be_bytes([bytes[i], bytes[i + 1]]);
        i += 2;
        if (0xd800..=0xdbff).contains(&u) && i + 1 < bytes.len() {
            let lo = u16::from_be_bytes([bytes[i], bytes[i + 1]]);
            if (0xdc00..=0xdfff).contains(&lo) {
                i += 2;
                let cp = 0x10000 + (((u as u32) - 0xd800) << 10) + ((lo as u32) - 0xdc00);
                out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                continue;
            }
        }
        out.push(char::from_u32(u as u32).unwrap_or('\u{fffd}'));
    }
    if i < bytes.len() {
        out.push('\u{fffd}');
    }
    out
}

fn decode_utf8_lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_with(bytes: &[u8], encoding: &str) -> Option<String> {
    let name = encoding.trim().to_ascii_lowercase();
    match name.as_str() {
        "utf-8" | "utf8" | "unicode-1-1-utf-8" => Some(decode_utf8_lossy(bytes)),
        "utf-16le" | "utf-16" => Some(decode_utf16le(bytes)),
        "utf-16be" => Some(decode_utf16be(bytes)),
        "windows-1251" | "cp1251" | "win-1251" | "x-cp1251" | "win1251" | "1251" => {
            Some(decode_cp1251(bytes))
        }
        "ibm866" | "cp866" | "866" | "dos-874" => Some(decode_cp866(bytes)),
        "koi8-r" | "koi8r" | "koi" | "koi8" => Some(decode_koi8r(bytes)),
        "iso-8859-1" | "latin1" | "iso8859-1" | "l1" | "windows-1252" | "cp1252" | "ascii"
        | "us-ascii" => Some(decode_latin1(bytes)),
        _ => None,
    }
}

fn find_chars(hay: &[char], needle: &str) -> Option<usize> {
    let pat: Vec<char> = needle.chars().collect();
    if pat.is_empty() || hay.len() < pat.len() {
        return None;
    }
    for i in 0..=hay.len() - pat.len() {
        if hay[i..i + pat.len()] == pat[..] {
            return Some(i);
        }
    }
    None
}

fn find_char(hay: &[char], c: char, from: usize) -> Option<usize> {
    (from..hay.len()).find(|&i| hay[i] == c)
}

fn parse_declared_name(chars: &[char], after: &[char]) -> Option<String> {
    let mut k = 0;
    while k < after.len() && after[k].is_whitespace() {
        k += 1;
    }
    if k >= after.len() || after[k] != '=' {
        return None;
    }
    k += 1;
    while k < after.len() && after[k].is_whitespace() {
        k += 1;
    }
    if k >= after.len() {
        return None;
    }
    let quote = if after[k] == '"' || after[k] == '\'' {
        let q = after[k];
        k += 1;
        Some(q)
    } else {
        None
    };
    let start = k;
    let mut name = String::new();
    while k < after.len() {
        let ch = after[k];
        if let Some(q) = quote {
            if ch == q {
                break;
            }
        } else if !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':' | '-')) {
            break;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':' | '-') {
            name.push(ch);
        } else if quote.is_none() {
            break;
        }
        k += 1;
    }
    let _ = (chars, start);
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn sniff_declared_encoding(bytes: &[u8]) -> Option<String> {
    let head_len = bytes.len().min(2048);
    let chars: Vec<char> = bytes[..head_len]
        .iter()
        .map(|&b| (b as char).to_ascii_lowercase())
        .collect();

    // <?xml ... encoding="..."?>
    let mut from = 0;
    while let Some(pos) = find_chars(&chars[from..], "<?xml") {
        let start = from + pos;
        let end = find_chars(&chars[start..], "?>")
            .map(|e| start + e)
            .unwrap_or(chars.len());
        let tag = &chars[start..end];
        if let Some(ep) = find_chars(tag, "encoding") {
            if let Some(name) = parse_declared_name(&chars, &tag[ep + "encoding".len()..]) {
                return Some(name);
            }
        }
        from = end + 1;
        if from >= chars.len() {
            break;
        }
    }

    // <meta ... charset=...>
    let mut from = 0;
    while let Some(pos) = find_chars(&chars[from..], "<meta") {
        let start = from + pos;
        let end = find_char(&chars, '>', start).unwrap_or(chars.len());
        let tag = &chars[start..end];
        if let Some(cp) = find_chars(tag, "charset") {
            if let Some(name) = parse_declared_name(&chars, &tag[cp + "charset".len()..]) {
                return Some(name);
            }
        }
        from = end + 1;
        if from >= chars.len() {
            break;
        }
    }
    None
}

pub fn decode_bytes(bytes: &[u8]) -> String {
    if bytes.len() >= 3 && bytes[0] == 0xef && bytes[1] == 0xbb && bytes[2] == 0xbf {
        return strip_control_chars(&decode_utf8_lossy(&bytes[3..]));
    }
    if bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] == 0xfe {
        return strip_control_chars(&decode_utf16le(&bytes[2..]));
    }
    if bytes.len() >= 2 && bytes[0] == 0xfe && bytes[1] == 0xff {
        return strip_control_chars(&decode_utf16be(&bytes[2..]));
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return strip_control_chars(s);
    }
    if let Some(declared) = sniff_declared_encoding(bytes) {
        if let Some(decoded) = decode_with(bytes, &declared) {
            return strip_control_chars(&decoded);
        }
    }
    strip_control_chars(&decode_cp1251(bytes))
}
