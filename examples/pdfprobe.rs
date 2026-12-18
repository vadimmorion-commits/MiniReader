use minireader::fixed::PageDocument;
fn main() {
    let path = std::env::args().nth(1).expect("path");
    let t = std::time::Instant::now();
    let doc = match minireader::pdf::PdfiumDoc::open(&path) {
        Ok(d) => d,
        Err(e) => { println!("open error: {}", e); return; }
    };
    println!("open ok in {:?}, pages {}", t.elapsed(), doc.page_count());
    {
        use minireader::fixed::PageDocument;
        let o = doc.outline();
        println!("outline: {} items", o.len());
        for it in o.iter().take(12) { println!("  {}{} -> {}", "  ".repeat(it.level), it.title, it.page + 1); }
        let t = std::time::Instant::now();
        let mut hits = 0;
        for p in 0..doc.page_count() {
            if doc.page_text(p).map_or(false, |x| x.to_lowercase().contains("the")) { hits += 1; }
        }
        println!("text search: {} pages with 'the' in {:?}", hits, t.elapsed());
    }
    println!("selection supported: {}", doc.supports_selection());
    for fy in [0.1f32, 0.2, 0.3, 0.4] {
        if let Some(c) = doc.char_at(0, 0.3, fy) {
            let txt = doc.text_range(0, c, Some(c + 25));
            let rects = doc.selection_rects(0, c, c + 24);
            println!("char_at(0.3,{fy}) = {c}; text {:?}; rects {}: {:?}", txt, rects.len(), rects.first());
            break;
        }
    }
    println!("size0 {:?}", doc.page_size(0));
    for (p, w) in [(0usize, 320), (0, 1200), (3, 1200)] {
        let t = std::time::Instant::now();
        match doc.render_page_native(p, w) {
            Ok(r) => println!("page {} w {} -> {}x{} in {:?}", p, w, r.w, r.h, t.elapsed()),
            Err(e) => println!("page {} w {} error: {}", p, w, e),
        }
    }
    let t = std::time::Instant::now();
    println!("outline items {} in {:?}", doc.outline().len(), t.elapsed());
}
