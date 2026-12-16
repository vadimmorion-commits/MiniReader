// Небольшой терпимый XML/HTML-ридер: дерево из элементов и текстовых узлов.

#[derive(Clone, Debug)]
pub enum NodeChild {
    Element(Node),
    Text(String),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<NodeChild>,
}

impl Node {
    pub fn new(tag: &str) -> Node {
        Node { tag: tag.to_string(), attrs: Vec::new(), children: Vec::new() }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn child_elements(&self, name: &str) -> Vec<&Node> {
        child_elements(self, name)
    }

    pub fn find_first(&self, name: &str) -> Option<&Node> {
        find_first(self, name)
    }

    pub fn find_all(&self, name: &str) -> Vec<&Node> {
        find_all(self, name)
    }

    pub fn text(&self) -> String {
        text_of(self)
    }
}

fn named_entity(body: &str) -> Option<char> {
    let ch = match body {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{00a0}',
        "mdash" => '\u{2014}',
        "ndash" => '\u{2013}',
        "laquo" => '\u{00ab}',
        "raquo" => '\u{00bb}',
        "hellip" => '\u{2026}',
        "copy" => '\u{00a9}',
        "reg" => '\u{00ae}',
        "trade" => '\u{2122}',
        "times" => '\u{00d7}',
        "deg" => '\u{00b0}',
        "shy" => '\u{00ad}',
        "rsquo" => '\u{2019}',
        "lsquo" => '\u{2018}',
        "ldquo" => '\u{201c}',
        "rdquo" => '\u{201d}',
        "bull" => '\u{2022}',
        "middot" => '\u{00b7}',
        "sect" => '\u{00a7}',
        "para" => '\u{00b6}',
        "thinsp" => '\u{2009}',
        "ensp" => '\u{2002}',
        "emsp" => '\u{2003}',
        "zwnj" => '\u{200c}',
        "zwj" => '\u{200d}',
        "minus" => '\u{2212}',
        "prime" => '\u{2032}',
        "Prime" => '\u{2033}',
        "dagger" => '\u{2020}',
        "laquo_" => '\u{00ab}',
        "bdquo" => '\u{201e}',
        "permil" => '\u{2030}',
        "euro" => '\u{20ac}',
        _ => return None,
    };
    Some(ch)
}

pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '&' {
            let mut j = i + 1;
            while j < chars.len()
                && (chars[j].is_ascii_alphanumeric() || chars[j] == '#' || chars[j] == '_')
            {
                j += 1;
                if j - i > 32 {
                    break;
                }
            }
            if j < chars.len() && chars[j] == ';' && j > i + 1 {
                let body: String = chars[i + 1..j].iter().collect();
                let mut replacement: Option<char> = None;
                if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
                    if !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                        if let Ok(code) = u32::from_str_radix(hex, 16) {
                            if code > 0 && code <= 0x10ffff {
                                replacement = char::from_u32(code);
                            }
                        }
                    }
                } else if let Some(dec) = body.strip_prefix('#') {
                    if !dec.is_empty() && dec.chars().all(|c| c.is_ascii_digit()) {
                        if let Ok(code) = dec.parse::<u32>() {
                            if code > 0 && code <= 0x10ffff {
                                replacement = char::from_u32(code);
                            }
                        }
                    }
                } else if body.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
                    && body.chars().all(|c| c.is_ascii_alphanumeric())
                {
                    replacement = named_entity(&body).or_else(|| named_entity(&body.to_lowercase()));
                }
                if let Some(ch) = replacement {
                    out.push(ch);
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_ascii_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{0b}' | '\u{0c}')
}

fn is_void_tag(name: &str) -> bool {
    matches!(
        name,
        "br" | "img" | "hr" | "meta" | "link" | "input" | "area" | "base" | "col" | "embed"
            | "source" | "track" | "wbr"
    )
}

pub fn parse_markup(src: &str) -> Node {
    parse_markup_opts(src, false)
}

pub fn parse_markup_html(src: &str) -> Node {
    parse_markup_opts(src, true)
}

struct Frame {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<NodeChild>,
}

fn close_one(stack: &mut Vec<Frame>) {
    if let Some(done) = stack.pop() {
        let node = Node { tag: done.tag, attrs: done.attrs, children: done.children };
        if let Some(parent) = stack.last_mut() {
            parent.children.push(NodeChild::Element(node));
        }
    }
}

fn parse_markup_opts(src: &str, html: bool) -> Node {
    let mut stack: Vec<Frame> = vec![Frame {
        tag: "#root".to_string(),
        attrs: Vec::new(),
        children: Vec::new(),
    }];
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut i = 0usize;

    macro_rules! add_text {
        ($s:expr) => {{
            let s: String = $s;
            if !s.is_empty() {
                if let Some(top) = stack.last_mut() {
                    top.children.push(NodeChild::Text(s));
                }
            }
        }};
    }

    while i < n {
        let lt = match src[i..].find('<') {
            Some(p) => i + p,
            None => {
                let s = decode_entities(&src[i..]);
                add_text!(s);
                break;
            }
        };
        if lt > i {
            let s = decode_entities(&src[i..lt]);
            add_text!(s);
        }

        if src[lt..].starts_with("<!--") {
            let end = src[lt + 4..].find("-->").map(|p| lt + 4 + p);
            i = match end {
                Some(e) => e + 3,
                None => n,
            };
            continue;
        }
        if src[lt..].starts_with("<![CDATA[") {
            let end = src[lt + 9..].find("]]>").map(|p| lt + 9 + p);
            let content = &src[lt + 9..end.unwrap_or(n)];
            if let Some(top) = stack.last_mut() {
                top.children.push(NodeChild::Text(content.to_string()));
            }
            i = match end {
                Some(e) => e + 3,
                None => n,
            };
            continue;
        }
        if src[lt..].starts_with("<!") || src[lt..].starts_with("<?") {
            let end = src[lt..].find('>').map(|p| lt + p);
            i = match end {
                Some(e) => e + 1,
                None => n,
            };
            continue;
        }

        // Разбор заголовка тега: <\s*(/?)\s*([A-Za-z][\w:.-]*)
        let head_slice_end = src[lt..]
            .char_indices()
            .take(96)
            .last()
            .map(|(idx, c)| lt + idx + c.len_utf8())
            .unwrap_or(src.len().min(lt + 96));
        let head_range = &src[lt..head_slice_end];
        let hc: Vec<char> = head_range.chars().collect();
        let parse_head = || -> Option<(bool, String, usize)> {
            let mut hi = 0usize;
            if hc.get(hi) != Some(&'<') {
                return None;
            }
            hi += 1;
            while hi < hc.len() && is_ascii_ws(hc[hi]) {
                hi += 1;
            }
            let mut closing = false;
            if hc.get(hi) == Some(&'/') {
                closing = true;
                hi += 1;
                while hi < hc.len() && is_ascii_ws(hc[hi]) {
                    hi += 1;
                }
            }
            if hi >= hc.len() || !hc[hi].is_ascii_alphabetic() {
                return None;
            }
            let start = hi;
            hi += 1;
            while hi < hc.len()
                && (hc[hi].is_ascii_alphanumeric() || matches!(hc[hi], '_' | ':' | '.' | '-'))
            {
                hi += 1;
            }
            let name: String = hc[start..hi].iter().collect();
            let consumed_bytes: usize = hc[..hi].iter().map(|c| c.len_utf8()).sum();
            Some((closing, name, consumed_bytes))
        };

        let (closing, mut name, head_len) = match parse_head() {
            Some(v) => v,
            None => {
                add_text!("<".to_string());
                i = lt + 1;
                continue;
            }
        };
        if html {
            name = name.to_lowercase();
        }

        let mut j = lt + head_len;
        let mut quote: Option<u8> = None;
        while j < n {
            let ch = bytes[j];
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                }
            } else if ch == b'"' || ch == b'\'' {
                quote = Some(ch);
            } else if ch == b'>' {
                break;
            }
            j += 1;
        }
        let raw = &src[lt + head_len..j.min(n)];
        i = if j < n { j + 1 } else { n };

        if closing {
            let mut k = stack.len().saturating_sub(1);
            if k > 0 {
                loop {
                    let same = stack[k].tag == name
                        || (html && stack[k].tag.to_lowercase() == name.to_lowercase());
                    if same {
                        while stack.len() > k {
                            close_one(&mut stack);
                        }
                        break;
                    }
                    if k == 1 {
                        break;
                    }
                    k -= 1;
                }
            }
            continue;
        }

        let raw_trimmed_end = raw.trim_end();
        let ends_slash = raw_trimmed_end.ends_with('/');
        let self_close = ends_slash || (html && is_void_tag(&name));

        let attr_src = if ends_slash {
            let trimmed = raw.trim();
            trimmed[..trimmed.len() - 1].trim_end()
        } else {
            raw
        };

        let mut attrs: Vec<(String, String)> = Vec::new();
        let ac: Vec<char> = attr_src.chars().collect();
        let mut p = 0usize;
        while p < ac.len() {
            while p < ac.len() && (is_ascii_ws(ac[p]) || ac[p] == '/' || ac[p] == '=') {
                p += 1;
            }
            if p >= ac.len() {
                break;
            }
            if matches!(ac[p], '<' | '>' | '"' | '\'') {
                p += 1;
                continue;
            }
            let key_start = p;
            while p < ac.len()
                && !is_ascii_ws(ac[p])
                && !matches!(ac[p], '=' | '/' | '<' | '>' | '"' | '\'')
            {
                p += 1;
            }
            let key: String = ac[key_start..p].iter().collect();
            if key.is_empty() {
                p += 1;
                continue;
            }
            let mut q = p;
            while q < ac.len() && is_ascii_ws(ac[q]) {
                q += 1;
            }
            let mut val = String::new();
            if q < ac.len() && ac[q] == '=' {
                q += 1;
                while q < ac.len() && is_ascii_ws(ac[q]) {
                    q += 1;
                }
                if q < ac.len() && (ac[q] == '"' || ac[q] == '\'') {
                    let quote_ch = ac[q];
                    q += 1;
                    let vstart = q;
                    while q < ac.len() && ac[q] != quote_ch {
                        q += 1;
                    }
                    val = ac[vstart..q].iter().collect();
                    if q < ac.len() {
                        q += 1;
                    }
                } else {
                    let vstart = q;
                    while q < ac.len()
                        && !is_ascii_ws(ac[q])
                        && !matches!(ac[q], '"' | '\'' | '>' | '<')
                    {
                        q += 1;
                    }
                    val = ac[vstart..q].iter().collect();
                }
                p = q;
            }
            let key = if html { key.to_lowercase() } else { key };
            let val = decode_entities(&val);
            if let Some(existing) = attrs.iter_mut().find(|(k, _)| *k == key) {
                existing.1 = val;
            } else {
                attrs.push((key, val));
            }
        }

        stack.push(Frame { tag: name, attrs, children: Vec::new() });
        if self_close {
            close_one(&mut stack);
        }
    }

    while stack.len() > 1 {
        close_one(&mut stack);
    }
    let root = stack.pop().unwrap_or(Frame {
        tag: "#root".to_string(),
        attrs: Vec::new(),
        children: Vec::new(),
    });
    Node { tag: root.tag, attrs: root.attrs, children: root.children }
}

pub fn local_name(tag: &str) -> &str {
    match tag.find(':') {
        Some(idx) => &tag[idx + 1..],
        None => tag,
    }
}

fn tag_matches(tag: &str, name: &str) -> bool {
    tag == name || local_name(tag).to_lowercase() == name.to_lowercase()
}

pub fn child_elements<'a>(node: &'a Node, name: &str) -> Vec<&'a Node> {
    let mut out = Vec::new();
    for c in &node.children {
        if let NodeChild::Element(e) = c {
            if name.is_empty() || tag_matches(&e.tag, name) {
                out.push(e);
            }
        }
    }
    out
}

pub fn find_first<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    for c in &node.children {
        if let NodeChild::Element(e) = c {
            if tag_matches(&e.tag, name) {
                return Some(e);
            }
            if let Some(deep) = find_first(e, name) {
                return Some(deep);
            }
        }
    }
    None
}

pub fn find_all<'a>(node: &'a Node, name: &str) -> Vec<&'a Node> {
    let mut out = Vec::new();
    collect_all(node, name, &mut out);
    out
}

fn collect_all<'a>(node: &'a Node, name: &str, out: &mut Vec<&'a Node>) {
    for c in &node.children {
        if let NodeChild::Element(e) = c {
            if tag_matches(&e.tag, name) {
                out.push(e);
            }
            collect_all(e, name, out);
        }
    }
}

pub fn text_of(node: &Node) -> String {
    let mut out = String::new();
    collect_text(node, &mut out);
    out
}

fn collect_text(node: &Node, out: &mut String) {
    for c in &node.children {
        match c {
            NodeChild::Text(s) => out.push_str(s),
            NodeChild::Element(e) => collect_text(e, out),
        }
    }
}
