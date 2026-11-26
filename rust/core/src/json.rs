//! A strict JSON parser (RFC 8259) for untrusted documents, written for
//! EIP-712 typed data.
//!
//! Unlike `serde_json::Value` it keeps every number as its exact source text
//! (no floats), keeps object members in document order, and refuses what a
//! lenient parser would quietly resolve:
//!
//! - a duplicate member name in one object (lenient parsers keep the last);
//! - input that is not UTF-8, a byte order mark, or anything after the value;
//! - raw control characters in strings and unpaired UTF-16 surrogates in
//!   `\u` escapes;
//! - nesting deeper than the caller's limit, or more values than its limit.
//!
//! Numbers are checked against the RFC grammar here; whether a fraction or an
//! exponent is acceptable is the caller's decision.

/// A parsed JSON value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    Null,
    Bool(bool),
    /// The number exactly as written, e.g. `-12`, `1.5e3`.
    Number(String),
    String(String),
    Array(Vec<Json>),
    /// Members in document order; names are unique.
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn kind(&self) -> &'static str {
        match self {
            Json::Null => "null",
            Json::Bool(_) => "a boolean",
            Json::Number(_) => "a number",
            Json::String(_) => "a string",
            Json::Array(_) => "an array",
            Json::Object(_) => "an object",
        }
    }

    /// The member `name` of an object.
    pub fn get(&self, name: &str) -> Option<&Json> {
        match self {
            Json::Object(m) => m.iter().find(|(k, _)| k == name).map(|(_, v)| v),
            _ => None,
        }
    }
}

/// Limits for one parse.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Most nested arrays and objects (the top-level value is depth 1).
    pub max_depth: usize,
    /// Most values in the whole document (every array, object, member value
    /// and element counts once).
    pub max_values: usize,
}

/// Parse exactly one JSON value spanning all of `input`. The error is a short
/// reason, for the caller to frame.
pub fn parse(input: &[u8], limits: Limits) -> Result<Json, String> {
    if input.starts_with(&[0xef, 0xbb, 0xbf]) {
        return Err("it starts with a byte order mark".into());
    }
    let text = std::str::from_utf8(input).map_err(|_| "it is not UTF-8 text".to_string())?;
    let mut p = Parser {
        s: text.as_bytes(),
        text,
        i: 0,
        values: 0,
        limits,
    };
    p.ws();
    let v = p.value(1)?;
    p.ws();
    if p.i != p.s.len() {
        return Err(format!(
            "unexpected text after the JSON value at byte {}",
            p.i
        ));
    }
    Ok(v)
}

struct Parser<'a> {
    s: &'a [u8],
    text: &'a str,
    i: usize,
    values: usize,
    limits: Limits,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at byte {}", c as char, self.i))
        }
    }

    fn literal(&mut self, word: &str, v: Json) -> Result<Json, String> {
        if self.s[self.i..].starts_with(word.as_bytes()) {
            self.i += word.len();
            Ok(v)
        } else {
            Err(format!("invalid literal at byte {}", self.i))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json, String> {
        self.values += 1;
        if self.values > self.limits.max_values {
            return Err(format!(
                "it has more than {} values",
                self.limits.max_values
            ));
        }
        match self.peek() {
            None => Err("it ends early".into()),
            Some(b'{') => {
                if depth > self.limits.max_depth {
                    return Err(format!(
                        "it is nested deeper than {} levels",
                        self.limits.max_depth
                    ));
                }
                self.object(depth)
            }
            Some(b'[') => {
                if depth > self.limits.max_depth {
                    return Err(format!(
                        "it is nested deeper than {} levels",
                        self.limits.max_depth
                    ));
                }
                self.array(depth)
            }
            Some(b'"') => Ok(Json::String(self.string()?)),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(format!("unexpected character at byte {}", self.i)),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json, String> {
        self.expect(b'{')?;
        let mut members: Vec<(String, Json)> = Vec::new();
        self.ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(Json::Object(members));
        }
        loop {
            self.ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected a member name at byte {}", self.i));
            }
            let at = self.i;
            let name = self.string()?;
            if members.iter().any(|(k, _)| *k == name) {
                return Err(format!(
                    "member \"{}\" appears twice in one object (byte {at})",
                    escape(&name)
                ));
            }
            self.ws();
            self.expect(b':')?;
            self.ws();
            let v = self.value(depth + 1)?;
            members.push((name, v));
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(Json::Object(members));
                }
                _ => return Err(format!("expected ',' or '}}' at byte {}", self.i)),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Json, String> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(Json::Array(items));
        }
        loop {
            self.ws();
            items.push(self.value(depth + 1)?);
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err(format!("expected ',' or ']' at byte {}", self.i)),
            }
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        self.i - start
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.i;
        let bad = |i: usize| format!("invalid number at byte {i}");
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        match self.peek() {
            Some(b'0') => self.i += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return Err(bad(start)),
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            if self.digits() == 0 {
                return Err(bad(start));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if self.digits() == 0 {
                return Err(bad(start));
            }
        }
        Ok(Json::Number(self.text[start..self.i].to_string()))
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let h = self
            .s
            .get(self.i..self.i + 4)
            .ok_or("a \\u escape ends early")?;
        let h = std::str::from_utf8(h).map_err(|_| "bad \\u escape")?;
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("bad \\u escape at byte {}", self.i));
        }
        self.i += 4;
        u32::from_str_radix(h, 16).map_err(|_| "bad \\u escape".into())
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let start = self.i;
            // Copy a run of plain characters at once.
            while self
                .peek()
                .is_some_and(|c| c != b'"' && c != b'\\' && c >= 0x20)
            {
                self.i += 1;
            }
            out.push_str(&self.text[start..self.i]);
            match self.peek() {
                None => return Err("a string is not closed".into()),
                Some(b'"') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.i += 1;
                    let c = self.peek().ok_or("a string is not closed")?;
                    self.i += 1;
                    match c {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let at = self.i;
                            let hi = self.hex4()?;
                            let code = if (0xd800..0xdc00).contains(&hi) {
                                if !self.s[self.i..].starts_with(b"\\u") {
                                    return Err(format!("unpaired surrogate escape at byte {at}"));
                                }
                                self.i += 2;
                                let lo = self.hex4()?;
                                if !(0xdc00..0xe000).contains(&lo) {
                                    return Err(format!("unpaired surrogate escape at byte {at}"));
                                }
                                0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00)
                            } else if (0xdc00..0xe000).contains(&hi) {
                                return Err(format!("unpaired surrogate escape at byte {at}"));
                            } else {
                                hi
                            };
                            out.push(char::from_u32(code).ok_or("bad \\u escape")?);
                        }
                        _ => return Err(format!("invalid escape at byte {}", self.i - 1)),
                    }
                }
                Some(_) => {
                    return Err(format!(
                        "a raw control character in a string at byte {}",
                        self.i
                    ))
                }
            }
        }
    }
}

/// A short, printable rendering of untrusted text for error messages.
pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for (n, c) in s.chars().enumerate() {
        if n == 64 {
            out.push_str("...");
            break;
        }
        if c.is_ascii_graphic() || c == ' ' {
            out.push(c);
        } else {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: Limits = Limits {
        max_depth: 8,
        max_values: 1000,
    };

    fn ok(s: &str) -> Json {
        parse(s.as_bytes(), L).unwrap_or_else(|e| panic!("{s}: {e}"))
    }

    fn err(s: &[u8]) -> String {
        parse(s, L).unwrap_err()
    }

    #[test]
    fn values() {
        assert_eq!(ok(" null "), Json::Null);
        assert_eq!(
            ok("[true,false]"),
            Json::Array(vec![Json::Bool(true), Json::Bool(false)])
        );
        assert_eq!(ok("-0.5e+3"), Json::Number("-0.5e+3".into()));
        assert_eq!(
            ok("123456789012345678901234567890"),
            Json::Number("123456789012345678901234567890".into())
        );
        assert_eq!(
            ok(r#""a\"\\\/\b\f\n\r\té😀""#),
            Json::String("a\"\\/\u{8}\u{c}\n\r\té😀".into())
        );
        let o = ok(r#"{"b":1,"a":{"c":[]}}"#);
        let Json::Object(m) = &o else { panic!() };
        assert_eq!(m[0].0, "b"); // document order kept
        assert_eq!(o.get("a").unwrap().get("c"), Some(&Json::Array(vec![])));
    }

    #[test]
    fn refusals() {
        for (s, want) in [
            (&br#"{"a":1,"a":2}"#[..], "appears twice"),
            (b"\xef\xbb\xbf{}", "byte order mark"),
            (b"{} x", "after the JSON value"),
            (b"{}{}", "after the JSON value"),
            (b"\"\xff\"", "not UTF-8"),
            (b"\"a\nb\"", "control character"),
            (br#""\ud800""#, "unpaired"),
            (br#""\udc00\ud800""#, "unpaired"),
            (br#""\ud800A""#, "unpaired"),
            (br#""\x""#, "invalid escape"),
            (b"01", "after the JSON value"),
            (b"1.", "invalid number"),
            (b"-", "invalid number"),
            (b"1e", "invalid number"),
            (b"+1", "unexpected character"),
            (b"[1,]", "unexpected character"),
            (b"{\"a\":1,}", "member name"),
            (b"[", "ends early"),
            (b"\"abc", "not closed"),
            (b"nul", "invalid literal"),
            (b"NaN", "unexpected character"),
            (b"", "ends early"),
        ] {
            let e = err(s);
            assert!(e.contains(want), "{:?}: {e}", String::from_utf8_lossy(s));
        }
    }

    #[test]
    fn limits() {
        let deep = format!("{}{}", "[".repeat(8), "]".repeat(8));
        ok(&deep);
        let deeper = format!("{}{}", "[".repeat(9), "]".repeat(9));
        assert!(err(deeper.as_bytes()).contains("nested deeper"));
        let many = format!("[{}0]", "0,".repeat(999));
        assert!(err(many.as_bytes()).contains("more than 1000 values"));
        let fine = format!("[{}0]", "0,".repeat(998));
        ok(&fine);
    }

    #[test]
    fn escape_is_printable() {
        assert_eq!(escape("a\u{202e}b"), "a\\u{202e}b");
        assert!(escape(&"x".repeat(100)).ends_with("..."));
    }
}
