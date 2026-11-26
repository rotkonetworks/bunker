//! One rule for every piece of untrusted text the review screen shows as
//! text: personal messages and the strings inside typed data.
//!
//! Text is shown only when every character is visible or ordinary layout.
//! Refused: control characters other than line feed and tab (a carriage
//! return only directly before a line feed), bidirectional overrides and
//! isolates, zero-width and other invisible format characters, private-use
//! characters and Unicode noncharacters. These are the characters that can
//! hide, reorder or fake what the screen shows.

/// Why `s` cannot be shown as text, or `Ok`.
pub fn check_printable(s: &str) -> Result<(), String> {
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' && chars.peek() == Some(&'\n') {
            continue;
        }
        if let Some(why) = refused(c) {
            return Err(format!("it contains {why} (U+{:04X})", c as u32));
        }
    }
    Ok(())
}

fn refused(c: char) -> Option<&'static str> {
    let u = c as u32;
    if c == '\n' || c == '\t' {
        return None;
    }
    if c.is_control() {
        return Some("a control character");
    }
    match u {
        0x202a..=0x202e | 0x2066..=0x2069 | 0x200e | 0x200f | 0x061c => {
            Some("a text direction control")
        }
        0x00ad
        | 0x034f
        | 0x115f
        | 0x1160
        | 0x17b4
        | 0x17b5
        | 0x180b..=0x180f
        | 0x200b..=0x200d
        | 0x2060..=0x2065
        | 0x206a..=0x206f
        | 0x3164
        | 0xfe00..=0xfe0f
        | 0xfeff
        | 0xffa0
        | 0xfff0..=0xfffb
        | 0x1bca0..=0x1bca3
        | 0x1d173..=0x1d17a
        | 0xe0000..=0xe0fff => Some("an invisible character"),
        0xe000..=0xf8ff | 0xf0000..=0x10ffff => Some("a private-use character"),
        _ if (0xfdd0..=0xfdef).contains(&u) || u & 0xfffe == 0xfffe => Some("a noncharacter"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable() {
        for ok in [
            "Sign in to example.com",
            "line 1\nline 2\r\nline 3\ttab",
            "Grüße, 日本語, emoji 😀",
            "",
        ] {
            check_printable(ok).unwrap_or_else(|e| panic!("{ok:?}: {e}"));
        }
        for (bad, want) in [
            ("a\rb", "control"),
            ("a\u{0}b", "control"),
            ("a\u{1b}[31m", "control"),
            ("a\u{7f}", "control"),
            ("a\u{85}", "control"),
            ("pay \u{202e}0001", "direction"),
            ("x\u{2066}y", "direction"),
            ("x\u{200b}y", "invisible"),
            ("x\u{feff}", "invisible"),
            ("x\u{e0041}", "invisible"),
            ("x\u{e000}", "private-use"),
            ("x\u{fffe}", "noncharacter"),
            ("x\u{1fffe}", "noncharacter"),
        ] {
            let e = check_printable(bad).unwrap_err();
            assert!(e.contains(want), "{bad:?}: {e}");
        }
    }
}
