pub const SCHEMES: [&str; 6] = ["http", "https", "rtsp", "rtmp", "srt", "udp"];

struct Address<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

fn parse(value: &str) -> Option<Address<'_>> {
    let text = value.trim();
    let cut = text.find("://")?;
    if !SCHEMES.iter().any(|s| text[..cut].eq_ignore_ascii_case(s)) {
        return None;
    }
    let start = cut + 3;
    let end = text[start..]
        .find(['/', '?', '#'])
        .map_or(text.len(), |i| start + i);
    let address = Address { text, start, end };
    address.is_valid().then_some(address)
}

impl Address<'_> {
    fn host(&self) -> &str {
        let authority = &self.text[self.start..self.end];
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        match host.rfind(':') {
            Some(i) if !host[i..].contains(']') => &host[..i],
            _ => host,
        }
    }

    fn is_valid(&self) -> bool {
        let authority = &self.text[self.start..self.end];
        let host = self.host();
        let port = authority
            .rsplit_once('@')
            .map_or(authority, |(_, h)| h)
            .get(host.len()..)
            .and_then(|p| p.strip_prefix(':'))
            .unwrap_or("");
        let number = port.is_empty()
            || (port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok());
        let bracketed = host.starts_with('[') && host.ends_with(']');
        let named = !host.contains(|c: char| {
            c.is_whitespace() || c.is_control() || "[]:<>\"\\^`{|}%".contains(c)
        });
        !host.is_empty() && number && (bracketed || named)
    }

    fn path(&self) -> &str {
        let rest = &self.text[self.end..];
        rest.find(['?', '#']).map_or(rest, |i| &rest[..i])
    }
}

pub fn is_address(value: &str) -> bool {
    parse(value).is_some()
}

pub fn without_query(value: &str) -> String {
    let Some(address) = parse(value) else {
        return value.to_owned();
    };
    let authority = &address.text[address.start..address.end];
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    format!(
        "{}{authority}{}",
        &address.text[..address.start],
        address.path()
    )
}

pub fn name(value: &str) -> String {
    let Some(address) = parse(value) else {
        return value.to_owned();
    };
    let path = address.path().trim_end_matches('/');
    let last = unescape(path.rsplit('/').next().unwrap_or(""));
    if last.is_empty() {
        address.host().to_lowercase()
    } else {
        last
    }
}

pub(crate) fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

pub fn first<'a>(candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    candidates
        .into_iter()
        .map(|c| c.trim().trim_matches('"'))
        .find(|c| is_address(c))
}

pub fn from_text(text: &str) -> Option<&str> {
    first(text.split('\n'))
}
