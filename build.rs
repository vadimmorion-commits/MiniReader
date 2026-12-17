// Собирает .res с иконкой приложения из icon/minireader-icon.ico без rc.exe
// (MSVC-ресурсного компилятора на машине нет) и прицепляет к exe линкером.
use std::env;
use std::fs;
use std::path::PathBuf;

fn push_u16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn push_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn res_entry(out: &mut Vec<u8>, data: &[u8], type_id: u16, name_id: u16, flags: u16) {
    push_u32(out, data.len() as u32); // DataSize
    push_u32(out, 32); // HeaderSize
    push_u16(out, 0xFFFF);
    push_u16(out, type_id);
    push_u16(out, 0xFFFF);
    push_u16(out, name_id);
    push_u32(out, 0); // DataVersion
    push_u16(out, flags);
    push_u16(out, 0x0409); // LanguageId
    push_u32(out, 0); // Version
    push_u32(out, 0); // Characteristics
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn main() {
    println!("cargo:rerun-if-changed=icon/minireader-icon.ico");
    let ico_path = PathBuf::from("icon/minireader-icon.ico");
    let Ok(ico) = fs::read(&ico_path) else { return };
    if ico.len() < 6 || ico[0..2] != [0, 0] || ico[2..4] != [1, 0] {
        return;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut images: Vec<(Vec<u8>, u8, u8, u8, u16, u16)> = Vec::new(); // data, w, h, colors, planes, bpp
    let mut dir = Vec::new(); // GRPICONDIRENTRY per image
    for i in 0..count {
        let e = 6 + i * 16;
        if e + 16 > ico.len() { break }
        let w = ico[e];
        let h = ico[e + 1];
        let colors = ico[e + 2];
        let planes = u16::from_le_bytes([ico[e + 4], ico[e + 5]]);
        let bpp = u16::from_le_bytes([ico[e + 6], ico[e + 7]]);
        let size = u32::from_le_bytes([ico[e + 8], ico[e + 9], ico[e + 10], ico[e + 11]]);
        let off = u32::from_le_bytes([ico[e + 12], ico[e + 13], ico[e + 14], ico[e + 15]]) as usize;
        if off + size as usize > ico.len() { continue }
        let id = (i + 1) as u16;
        images.push((ico[off..off + size as usize].to_vec(), w, h, colors, planes, bpp));
        dir.push((size, id));
    }
    if images.is_empty() { return }

    // Группа иконок: GRPICONDIR + GRPICONDIRENTRY (14 байт на изображение).
    let mut group: Vec<u8> = Vec::new();
    push_u16(&mut group, 0);
    push_u16(&mut group, 1);
    push_u16(&mut group, images.len() as u16);
    for (size, id) in &dir {
        let (data, w, h, colors, planes, bpp) = &images[*id as usize - 1];
        let _ = data;
        group.push(*w);
        group.push(*h);
        group.push(*colors);
        group.push(0);
        push_u16(&mut group, *planes);
        push_u16(&mut group, *bpp);
        push_u32(&mut group, *size);
        push_u16(&mut group, *id);
    }

    let mut res: Vec<u8> = Vec::new();
    // Нулевой заголовок .res (res32): DataSize=0, HeaderSize=32, тип/имя 0.
    push_u32(&mut res, 0);
    push_u32(&mut res, 32);
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0);
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0);
    push_u32(&mut res, 0);
    push_u16(&mut res, 0);
    push_u16(&mut res, 0);
    push_u32(&mut res, 0);
    push_u32(&mut res, 0);
    for (i, (data, ..)) in images.iter().enumerate() {
        res_entry(&mut res, data, 3 /* RT_ICON */, (i + 1) as u16, 0x1010);
    }
    res_entry(&mut res, &group, 14 /* RT_GROUP_ICON */, 1, 0x1030);

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let res_path = out_dir.join("minireader.res");
    fs::write(&res_path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}
