// Минимальный ZIP-ридер: центральный каталог + записи stored/deflate.

use crate::encoding::decode_bytes;
use crate::inflate::inflate_raw;

#[derive(Clone, Debug)]
pub struct ZipArchive {
    pub entries: Vec<(String, Vec<u8>)>,
    lower_index: Vec<(String, String)>,
}

impl ZipArchive {
    pub fn names(&self) -> Vec<&str> {
        self.entries.iter().map(|(n, _)| n.as_str()).collect()
    }

    pub fn canonical(&self, name: &str) -> Option<&str> {
        if let Some((n, _)) = self.entries.iter().find(|(n, _)| n == name) {
            return Some(n.as_str());
        }
        let lower = name.to_lowercase();
        self.lower_index
            .iter()
            .find(|(l, _)| *l == lower)
            .map(|(_, orig)| orig.as_str())
    }

    pub fn has(&self, name: &str) -> bool {
        self.canonical(name).is_some()
    }

    pub fn bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let key = match self.canonical(name) {
            Some(k) => k.to_string(),
            None => return Ok(None),
        };
        Ok(self.entries.iter().find(|(n, _)| *n == key).map(|(_, d)| d.clone()))
    }

    pub fn text(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.bytes(name)?.map(|d| decode_bytes(&d)))
    }
}

fn u16le(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([bytes[off], bytes[off + 1]])
}

fn u32le(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

pub fn read_zip(bytes: &[u8]) -> Result<ZipArchive, String> {
    if bytes.len() < 22 {
        return Err("Файл не похож на EPUB: не найден ZIP-каталог".into());
    }
    let mut eocd: Option<usize> = None;
    let min_pos = bytes.len().saturating_sub(65558);
    let mut i = bytes.len() - 22;
    loop {
        if u32le(bytes, i) == 0x06054b50 {
            eocd = Some(i);
            break;
        }
        if i == min_pos {
            break;
        }
        i -= 1;
    }
    let eocd = match eocd {
        Some(p) => p,
        None => return Err("Файл не похож на EPUB: не найден ZIP-каталог".into()),
    };

    let count = u16le(bytes, eocd + 10) as usize;
    let mut cd = u32le(bytes, eocd + 16) as usize;

    let mut metas: Vec<(String, u16, u32, usize)> = Vec::new();
    for _ in 0..count {
        if cd + 46 > bytes.len() || u32le(bytes, cd) != 0x02014b50 {
            break;
        }
        let flags = u16le(bytes, cd + 8);
        let method = u16le(bytes, cd + 10);
        let comp_size = u32le(bytes, cd + 20);
        let name_len = u16le(bytes, cd + 28) as usize;
        let extra_len = u16le(bytes, cd + 30) as usize;
        let comment_len = u16le(bytes, cd + 32) as usize;
        let local_off = u32le(bytes, cd + 42) as usize;
        if cd + 46 + name_len > bytes.len() {
            break;
        }
        let name_bytes = &bytes[cd + 46..cd + 46 + name_len];
        let mut name = String::from_utf8_lossy(name_bytes).into_owned();
        if (flags & 0x800) == 0 && name.contains('\u{FFFD}') {
            name = decode_cp1251(name_bytes);
        }
        let name = name.replace('\\', "/");
        metas.retain(|(n, _, _, _)| *n != name);
        metas.push((name, method, comp_size, local_off));
        cd += 46 + name_len + extra_len + comment_len;
    }
    if metas.is_empty() {
        return Err("ZIP-архив пуст или повреждён".into());
    }

    let mut entries: Vec<(String, Vec<u8>)> = Vec::with_capacity(metas.len());
    for (name, method, comp_size, local_off) in metas {
        if local_off + 30 > bytes.len() || u32le(bytes, local_off) != 0x04034b50 {
            return Err(format!("ZIP: повреждён заголовок файла {}", name));
        }
        let name_len = u16le(bytes, local_off + 26) as usize;
        let extra_len = u16le(bytes, local_off + 28) as usize;
        let start = local_off + 30 + name_len + extra_len;
        let end = start.saturating_add(comp_size as usize).min(bytes.len());
        let raw = if start <= bytes.len() { &bytes[start..end] } else { &[][..] };
        let data = match method {
            0 => raw.to_vec(),
            8 => inflate_raw(raw)?,
            _ => {
                return Err(format!(
                    "ZIP: неподдерживаемый метод сжатия {} ({})",
                    method, name
                ))
            }
        };
        entries.push((name, data));
    }

    let lower_index = entries
        .iter()
        .map(|(n, _)| (n.to_lowercase(), n.clone()))
        .collect();

    Ok(ZipArchive { entries, lower_index })
}

fn decode_cp1251(bytes: &[u8]) -> String {
    const HIGH: [char; 128] = [
        '\u{0402}', '\u{0403}', '\u{201a}', '\u{0453}', '\u{201e}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{20ac}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040a}', '\u{040c}',
        '\u{040b}', '\u{040f}', '\u{0452}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{fffd}', '\u{2122}', '\u{0459}', '\u{203a}',
        '\u{045a}', '\u{045c}', '\u{045b}', '\u{045f}', '\u{00a0}', '\u{040e}', '\u{045e}',
        '\u{0408}', '\u{00a4}', '\u{0490}', '\u{00a6}', '\u{00a7}', '\u{0401}', '\u{00a9}',
        '\u{0404}', '\u{00ab}', '\u{00ac}', '\u{00ad}', '\u{00ae}', '\u{0407}', '\u{00b0}',
        '\u{00b1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00b5}', '\u{00b6}', '\u{00b7}',
        '\u{0451}', '\u{2116}', '\u{0454}', '\u{00bb}', '\u{0458}', '\u{0405}', '\u{0455}',
        '\u{0457}', '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}',
        '\u{0416}', '\u{0417}', '\u{0418}', '\u{0419}', '\u{041a}', '\u{041b}', '\u{041c}',
        '\u{041d}', '\u{041e}', '\u{041f}', '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}',
        '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}', '\u{0428}', '\u{0429}', '\u{042a}',
        '\u{042b}', '\u{042c}', '\u{042d}', '\u{042e}', '\u{042f}', '\u{0430}', '\u{0431}',
        '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}', '\u{0438}',
        '\u{0439}', '\u{043a}', '\u{043b}', '\u{043c}', '\u{043d}', '\u{043e}', '\u{043f}',
        '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}',
        '\u{0447}', '\u{0448}', '\u{0449}', '\u{044a}', '\u{044b}', '\u{044c}', '\u{044d}',
        '\u{044e}', '\u{044f}',
    ];
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(HIGH[(b - 0x80) as usize]);
        }
    }
    out
}
