//! UR (BCR-2020-005) framing for QR codes: a bounded multi-part decoder for
//! what the camera reads and an encoder for what the screen shows.

use std::sync::{Arc, Mutex};

use crate::cbor::{self, Value};
use crate::error::{BignerError, Result};

/// Longest single QR text accepted.
pub const MAX_FRAME_CHARS: usize = 4096;
/// Most fragments a multi-part UR may claim.
pub const MAX_PARTS: u64 = 1024;
/// Largest reassembled message.
pub const MAX_MESSAGE: u64 = 96 * 1024;

/// UR types the camera accepts.
const ACCEPTED: &[&str] = &["eth-sign-request"];

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DecodeProgress {
    /// True once the full message is available from [`UrDecoder::result`].
    pub complete: bool,
    /// UR type of the code being scanned, e.g. "eth-sign-request".
    pub ur_type: String,
    /// Distinct frames accepted so far (repeated reads are not counted).
    pub frames_received: u32,
    /// Number of fragments the message was split into (1 for single-part).
    pub total_parts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ScannedUr {
    pub ur_type: String,
    /// The UR message: CBOR bytes.
    pub cbor: Vec<u8>,
}

#[derive(Default)]
struct DecState {
    ur_type: Option<String>,
    total: u64,
    message_length: u64,
    frames: u32,
    seen: std::collections::HashSet<u64>,
    decoder: ur::Decoder,
    result: Option<Vec<u8>>,
}

/// Feed it every QR string the camera reads; it reports progress and, once
/// complete, holds the message. Frames from a different code are refused;
/// call `reset` to start over.
#[derive(uniffi::Object)]
pub struct UrDecoder {
    state: Mutex<DecState>,
}

fn qr(m: &str) -> BignerError {
    BignerError::qr(m)
}

fn parse_header(frame: &str) -> Result<(String, Option<(u64, u64)>)> {
    let rest = frame
        .strip_prefix("ur:")
        .ok_or_else(|| qr("This QR code is not a UR code from a wallet."))?;
    let mut parts = rest.split('/');
    let ty = parts.next().unwrap_or_default().to_string();
    let second = parts.next();
    let third = parts.next();
    if parts.next().is_some() || second.is_none() {
        return Err(qr("This QR code is not a well-formed UR."));
    }
    if ty.is_empty() || !ty.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') {
        return Err(qr("This QR code has an invalid UR type."));
    }
    let seq = match third {
        None => None,
        Some(_) => {
            let (a, b) = second
                .unwrap_or_default()
                .split_once('-')
                .ok_or_else(|| qr("This QR code has invalid part numbers."))?;
            let a: u64 = a.parse().map_err(|_| qr("This QR code has invalid part numbers."))?;
            let b: u64 = b.parse().map_err(|_| qr("This QR code has invalid part numbers."))?;
            if a == 0 || b == 0 || b > MAX_PARTS {
                return Err(qr("This QR code claims too many parts."));
            }
            Some((a, b))
        }
    };
    Ok((ty, seq))
}

/// Check the fountain part header before the `ur` crate sees it.
fn check_part(cbor_bytes: &[u8], total: u64) -> Result<u64> {
    let v = cbor::decode(cbor_bytes).map_err(|_| qr("A QR frame is corrupt."))?;
    let Value::Array(items) = v else {
        return Err(qr("A QR frame is corrupt."));
    };
    let [Value::Uint(_seq), Value::Uint(seq_len), Value::Uint(msg_len), Value::Uint(_crc), Value::Bytes(data)] =
        items.as_slice()
    else {
        return Err(qr("A QR frame is corrupt."));
    };
    let frag = data.len() as u64;
    if *seq_len != total || *seq_len > MAX_PARTS {
        return Err(qr("A QR frame's part count does not match."));
    }
    if *msg_len == 0 || *msg_len > MAX_MESSAGE {
        return Err(qr("The QR message is too large."));
    }
    // Fragment length must be what the encoder would have chosen.
    if frag == 0 || frag * seq_len < *msg_len || frag * (seq_len - 1) >= *msg_len {
        return Err(qr("A QR frame's sizes are inconsistent."));
    }
    Ok(*msg_len)
}

impl UrDecoder {
    fn receive_inner(&self, frame: &str) -> Result<DecodeProgress> {
        let mut st = self.state.lock().map_err(|_| BignerError::internal("Decoder state poisoned."))?;
        if frame.len() > MAX_FRAME_CHARS {
            return Err(qr("This QR code is too large."));
        }
        let frame = frame.trim().to_ascii_lowercase();
        let (ty, seq) = parse_header(&frame)?;
        // Bytewords payload: lowercase letters, two per byte, at least the
        // 4-byte CRC. Checked here so the `ur` crate only sees sane input.
        let payload = frame.rsplit('/').next().unwrap_or_default();
        if payload.len() < 10 || payload.len() % 2 != 0 || !payload.bytes().all(|c| c.is_ascii_lowercase()) {
            return Err(qr("This QR code is corrupt."));
        }
        if !ACCEPTED.contains(&ty.as_str()) {
            return Err(qr(&format!(
                "This QR code is a {ty}; Bigner reads only eth-sign-request codes from MetaMask or Rabby."
            )));
        }
        if let Some(t) = &st.ur_type {
            if *t != ty {
                return Err(qr("This QR code belongs to a different request. Start the scan again."));
            }
        }
        if st.result.is_some() {
            return Ok(progress(&st, true));
        }
        match seq {
            None => {
                let (_, msg) = ur::ur::decode(&frame).map_err(|_| qr("This QR code is corrupt."))?;
                if msg.len() as u64 > MAX_MESSAGE {
                    return Err(qr("The QR message is too large."));
                }
                st.ur_type = Some(ty);
                st.total = 1;
                st.frames = 1;
                st.result = Some(msg);
            }
            Some((seq_num, total)) => {
                if st.ur_type.is_some() && st.total != total {
                    return Err(qr("This QR code belongs to a different request. Start the scan again."));
                }
                // The camera reads the same frame many times: ignore repeats.
                if st.seen.contains(&seq_num) {
                    return Ok(progress(&st, false));
                }
                if st.seen.len() as u64 >= total * 4 + 64 {
                    return Err(qr("Too many frames without completing; start the scan again."));
                }
                let (_, part) = ur::ur::decode(&frame).map_err(|_| qr("A QR frame is corrupt."))?;
                let msg_len = check_part(&part, total)?;
                if st.ur_type.is_some() && st.message_length != msg_len {
                    return Err(qr("This QR code belongs to a different request. Start the scan again."));
                }
                st.decoder
                    .receive(&frame)
                    .map_err(|_| qr("A QR frame does not fit with the others. Start the scan again."))?;
                st.ur_type = Some(ty);
                st.total = total;
                st.message_length = msg_len;
                st.seen.insert(seq_num);
                st.frames += 1;
                if st.decoder.complete() {
                    let msg = st
                        .decoder
                        .message()
                        .map_err(|_| qr("The scanned QR message failed its checksum."))?
                        .ok_or_else(|| qr("The scanned QR message is incomplete."))?;
                    st.result = Some(msg);
                }
            }
        }
        let done = st.result.is_some();
        Ok(progress(&st, done))
    }
}

fn progress(st: &DecState, complete: bool) -> DecodeProgress {
    DecodeProgress {
        complete,
        ur_type: st.ur_type.clone().unwrap_or_default(),
        frames_received: st.frames,
        total_parts: st.total as u32,
    }
}

impl Default for UrDecoder {
    fn default() -> Self {
        Self { state: Mutex::new(DecState::default()) }
    }
}

#[uniffi::export]
impl UrDecoder {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Feed one scanned QR string (case-insensitive).
    pub fn receive(&self, frame: String) -> Result<DecodeProgress> {
        self.receive_inner(&frame)
    }

    /// The complete message, or None while frames are still missing.
    pub fn result(&self) -> Option<ScannedUr> {
        let st = self.state.lock().ok()?;
        Some(ScannedUr { ur_type: st.ur_type.clone()?, cbor: st.result.clone()? })
    }

    /// Forget everything received so far.
    pub fn reset(&self) {
        if let Ok(mut st) = self.state.lock() {
            *st = DecState::default();
        }
    }
}

// ---- encoder ------------------------------------------------------------------

enum EncState {
    Single(String),
    Multi(ur::Encoder<'static>),
}

/// Produces the QR strings to show. For a single-part UR `next_part` always
/// returns the same string; for a multi-part UR it returns an endless fountain
/// sequence: show each for ~100-200 ms in a loop.
#[derive(uniffi::Object)]
pub struct UrEncoder {
    state: Mutex<EncState>,
    parts: u32,
}

impl UrEncoder {
    pub(crate) fn new(cbor: &[u8], ur_type: &'static str, max_fragment_len: u32) -> Result<Self> {
        let max = max_fragment_len.clamp(10, 2000) as usize;
        if cbor.len() <= max {
            let s = ur::ur::encode(cbor, &ur::ur::Type::Custom(ur_type));
            return Ok(Self { state: Mutex::new(EncState::Single(s)), parts: 1 });
        }
        let enc = ur::Encoder::new(cbor, max, ur_type)
            .map_err(|_| BignerError::internal("Could not encode the QR code."))?;
        let parts = enc.fragment_count() as u32;
        Ok(Self { state: Mutex::new(EncState::Multi(enc)), parts })
    }
}

#[uniffi::export]
impl UrEncoder {
    /// Next QR string to display (lowercase UR; upper-case it for a denser
    /// alphanumeric QR if the QR library supports that).
    pub fn next_part(&self) -> Result<String> {
        let mut st = self.state.lock().map_err(|_| BignerError::internal("Encoder state poisoned."))?;
        match &mut *st {
            EncState::Single(s) => Ok(s.clone()),
            EncState::Multi(e) => e.next_part().map_err(|_| BignerError::internal("Could not encode the QR code.")),
        }
    }

    /// Number of fragments (1 means a static single QR code).
    pub fn part_count(&self) -> u32 {
        self.parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_and_multi_roundtrip() {
        let msg: Vec<u8> = {
            let mut w = cbor::Writer::new();
            w.bytes(&[7u8; 500]);
            w.0
        };
        let enc = UrEncoder::new(&msg, "eth-sign-request", 100).unwrap();
        assert!(enc.part_count() > 1);
        let dec = UrDecoder::new();
        // Skip the first two pure fragments; the fountain fills them in.
        enc.next_part().unwrap();
        enc.next_part().unwrap();
        let mut done = false;
        for _ in 0..100 {
            let p = dec.receive(enc.next_part().unwrap().to_uppercase()).unwrap();
            if p.complete {
                done = true;
                break;
            }
        }
        assert!(done);
        assert_eq!(dec.result().unwrap().cbor, msg);

        let enc = UrEncoder::new(&msg[..50], "eth-sign-request", 100).unwrap();
        let s = enc.next_part().unwrap();
        assert!(s.starts_with("ur:eth-sign-request/") && s.matches('/').count() == 1);
        let dec = UrDecoder::new();
        assert!(dec.receive(s).unwrap().complete);
    }

    #[test]
    fn repeated_frames_do_not_exhaust() {
        let msg: Vec<u8> = {
            let mut w = cbor::Writer::new();
            w.bytes(&[3u8; 300]);
            w.0
        };
        let enc = UrEncoder::new(&msg, "eth-sign-request", 100).unwrap();
        let first = enc.next_part().unwrap();
        let dec = UrDecoder::new();
        for _ in 0..500 {
            assert!(!dec.receive(first.clone()).unwrap().complete);
        }
        let mut done = false;
        for _ in 0..50 {
            if dec.receive(enc.next_part().unwrap()).unwrap().complete {
                done = true;
                break;
            }
        }
        assert!(done);
    }

    #[test]
    fn no_panics_on_mutated_frames() {
        let msg: Vec<u8> = {
            let mut w = cbor::Writer::new();
            w.bytes(&[5u8; 250]);
            w.0
        };
        let multi = UrEncoder::new(&msg, "eth-sign-request", 100).unwrap();
        let single = UrEncoder::new(&msg[..40], "eth-sign-request", 100).unwrap();
        let mut frames: Vec<String> = (0..5).map(|_| multi.next_part().unwrap()).collect();
        frames.push(single.next_part().unwrap());
        let subst = ['a', 'z', '0', '/', '-', ':', 'é', ' ', 'q'];
        for f in &frames {
            let chars: Vec<char> = f.chars().collect();
            for n in 0..chars.len() {
                let _ = UrDecoder::new().receive(chars[..n].iter().collect());
            }
            for i in 0..chars.len() {
                for c in subst {
                    let mut m = chars.clone();
                    m[i] = c;
                    let d = UrDecoder::new();
                    let _ = d.receive(m.iter().collect());
                    let _ = d.receive(f.clone());
                }
            }
        }
        for h in ["1-1", "0-2", "3-2", "2-0", "1-", "-1", "99999999999-1"] {
            let segs: Vec<&str> = frames[0].split('/').collect();
            let p = format!("{}/{}/{}", segs[0], h, segs[2]);
            let _ = UrDecoder::new().receive(p);
        }
    }

    #[test]
    fn refusals() {
        let dec = UrDecoder::new();
        assert!(dec.receive("hello".into()).is_err());
        assert!(dec.receive("ur:crypto-psbt/aeaeae".into()).is_err());
        assert!(dec.receive("ur:eth-sign-request/1-99999/lpad".into()).is_err());
        assert!(dec.receive("x".repeat(MAX_FRAME_CHARS + 1)).is_err());
    }
}
