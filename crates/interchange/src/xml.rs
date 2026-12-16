//! Small tolerant XML reader shared by the interchange parsers.

#[derive(Debug, Clone)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    pub text: String,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn child<'a>(&'a self, name: &str) -> Option<&'a Element> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
}

pub fn parse_xml(text: &str) -> Result<Element, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut pos = 0usize;
    skip_misc(&chars, &mut pos);
    let root = read_element(&chars, &mut pos)?;
    Ok(root)
}

fn skip_misc(chars: &[char], pos: &mut usize) {
    loop {
        skip_space(chars, pos);
        if starts_with(chars, *pos, "<?") {
            skip_until(chars, pos, "?>");
        } else if starts_with(chars, *pos, "<!--") {
            skip_until(chars, pos, "-->");
        } else if starts_with(chars, *pos, "<!") {
            skip_doctype(chars, pos);
        } else {
            return;
        }
    }
}

fn skip_doctype(chars: &[char], pos: &mut usize) {
    let mut depth = 0i32;
    while *pos < chars.len() {
        match chars[*pos] {
            '[' => depth += 1,
            ']' => depth -= 1,
            '>' if depth <= 0 => {
                *pos += 1;
                return;
            }
            _ => {}
        }
        *pos += 1;
    }
}

fn starts_with(chars: &[char], pos: usize, pat: &str) -> bool {
    let pat: Vec<char> = pat.chars().collect();
    pos + pat.len() <= chars.len() && chars[pos..pos + pat.len()] == pat[..]
}

fn skip_until(chars: &[char], pos: &mut usize, pat: &str) {
    while *pos < chars.len() && !starts_with(chars, *pos, pat) {
        *pos += 1;
    }
    *pos = (*pos + pat.chars().count()).min(chars.len());
}

fn skip_space(chars: &[char], pos: &mut usize) {
    while *pos < chars.len() && chars[*pos].is_whitespace() {
        *pos += 1;
    }
}

fn read_element(chars: &[char], pos: &mut usize) -> Result<Element, String> {
    if *pos >= chars.len() || chars[*pos] != '<' {
        return Err("expected '<'".into());
    }
    *pos += 1;
    let name = read_name(chars, pos)?;
    let mut attrs = Vec::new();
    loop {
        skip_space(chars, pos);
        if *pos >= chars.len() {
            return Err(format!("unterminated <{name}>"));
        }
        match chars[*pos] {
            '/' => {
                *pos += 1;
                if *pos < chars.len() && chars[*pos] == '>' {
                    *pos += 1;
                }
                return Ok(Element {
                    name,
                    attrs,
                    children: Vec::new(),
                    text: String::new(),
                });
            }
            '>' => {
                *pos += 1;
                break;
            }
            _ => {
                let key = read_name(chars, pos)?;
                skip_space(chars, pos);
                let mut value = String::new();
                if *pos < chars.len() && chars[*pos] == '=' {
                    *pos += 1;
                    skip_space(chars, pos);
                    value = read_quoted(chars, pos)?;
                }
                attrs.push((key, value));
            }
        }
    }
    let mut children = Vec::new();
    let mut text = String::new();
    loop {
        if *pos >= chars.len() {
            return Err(format!("unterminated <{name}>"));
        }
        if starts_with(chars, *pos, "</") {
            *pos += 2;
            let _ = read_name(chars, pos);
            skip_until(chars, pos, ">");
            return Ok(Element {
                name,
                attrs,
                children,
                text,
            });
        }
        if starts_with(chars, *pos, "<!--") {
            skip_until(chars, pos, "-->");
            continue;
        }
        if starts_with(chars, *pos, "<![CDATA[") {
            *pos += 9;
            let start = *pos;
            skip_until(chars, pos, "]]>");
            let end = (*pos).saturating_sub(3).max(start);
            text.extend(&chars[start..end]);
            continue;
        }
        if starts_with(chars, *pos, "<?") {
            skip_until(chars, pos, "?>");
            continue;
        }
        if starts_with(chars, *pos, "<!") {
            skip_doctype(chars, pos);
            continue;
        }
        if chars[*pos] == '<' {
            children.push(read_element(chars, pos)?);
            continue;
        }
        let start = *pos;
        while *pos < chars.len() && chars[*pos] != '<' {
            *pos += 1;
        }
        text.push_str(&unescape(&chars[start..*pos].iter().collect::<String>()));
    }
}

fn read_name(chars: &[char], pos: &mut usize) -> Result<String, String> {
    let start = *pos;
    while *pos < chars.len() {
        let c = chars[*pos];
        if c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':') {
            *pos += 1;
        } else {
            break;
        }
    }
    if start == *pos {
        return Err("expected a name".into());
    }
    Ok(chars[start..*pos].iter().collect())
}

fn read_quoted(chars: &[char], pos: &mut usize) -> Result<String, String> {
    if *pos >= chars.len() {
        return Err("unterminated attribute".into());
    }
    let quote = chars[*pos];
    if quote != '"' && quote != '\'' {
        return Err("expected a quoted attribute value".into());
    }
    *pos += 1;
    let start = *pos;
    while *pos < chars.len() && chars[*pos] != quote {
        *pos += 1;
    }
    let raw: String = chars[start..*pos].iter().collect();
    if *pos < chars.len() {
        *pos += 1;
    }
    Ok(unescape(&raw))
}

pub fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find('&') {
        out.push_str(&rest[..idx]);
        let tail = &rest[idx..];
        let Some(semi) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..semi];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                if let Ok(n) = u32::from_str_radix(&entity[2..], 16)
                    && let Some(c) = char::from_u32(n)
                {
                    out.push(c);
                }
            }
            _ if entity.starts_with('#') => {
                if let Ok(n) = entity[1..].parse::<u32>()
                    && let Some(c) = char::from_u32(n)
                {
                    out.push(c);
                }
            }
            _ => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &tail[semi + 1..];
    }
    out.push_str(rest);
    out
}

pub fn flatten<'a>(node: &'a Element, out: &mut Vec<&'a Element>) {
    for kid in &node.children {
        out.push(kid);
        flatten(kid, out);
    }
}
