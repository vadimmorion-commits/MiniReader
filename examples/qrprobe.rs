fn main() {
    let a: Vec<String> = std::env::args().collect();
    let q = match a.get(2) { Some(m) => minireader::qr::encode_with_mask(&a[1], m.parse().unwrap()), None => minireader::qr::encode(&a[1]) }.unwrap();
    for y in 0..q.size { println!("{}", (0..q.size).map(|x| if q.dark(x, y) { '1' } else { '0' }).collect::<String>()); }
}
