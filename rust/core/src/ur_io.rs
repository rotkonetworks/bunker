//! UR (BCR-2020-005) framing for QR codes: a bounded multi-part decoder for
//! what the camera reads and an encoder for what the screen shows.

use std::sync::{Arc, Mutex};

use crate::cbor::{self, Value};
use crate::error::{BunkerError, Result};

/// Longest single QR text accepted.
pub const MAX_FRAME_CHARS: usize = 4096;
/// Most fragments a multi-part sign request may claim.
pub const MAX_PARTS: u64 = 1024;
/// Largest reassembled sign request.
pub const MAX_MESSAGE: u64 = 96 * 1024;
/// Most fragments a token list may claim: a full 512 KiB list needs
/// fragments of at least 256 bytes.
pub const MAX_TOKEN_LIST_PARTS: u64 = 2048;

/// UR types the camera accepts, with their part and message limits.
const ACCEPTED: &[(&str, Limits)] = &[
    (
        "eth-sign-request",
        Limits {
            parts: MAX_PARTS,
            message: MAX_MESSAGE,
        },
    ),
    (
        crate::tokenlist::UR_TOKEN_LIST,
        Limits {
            parts: MAX_TOKEN_LIST_PARTS,
            message: crate::tokenlist::MAX_LIST_BYTES as u64,
        },
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Limits {
    parts: u64,
    message: u64,
}

fn limits_of(ty: &str) -> Option<Limits> {
    ACCEPTED.iter().find(|(t, _)| *t == ty).map(|(_, l)| *l)
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DecodeProgress {
    /// True once the full message is available from [`UrDecoder::result`].
    pub complete: bool,
    /// UR type of the code being scanned: "eth-sign-request" or
    /// "bunker-token-list".
    pub ur_type: String,
    /// Distinct frames accepted so far (repeated reads are not counted).
    pub frames_received: u32,
    /// Number of fragments the message was split into (1 for single-part).
    pub total_parts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ScannedUr {
    /// "eth-sign-request" (review it) or "bunker-token-list" (verify it with
    /// `verify_token_list` and offer the import).
    pub ur_type: String,
    /// The UR message: CBOR bytes.
    pub cbor: Vec<u8>,
}

#[derive(Default)]
struct DecState {
    ur_type: Option<String>,
    total: u64,
    message_length: u64,
    /// CRC-32 of the whole message, from the first part's header.
    checksum: u32,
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

fn qr(m: &str) -> BunkerError {
    BunkerError::qr(m)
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
    if ty.is_empty()
        || !ty
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return Err(qr("This QR code has an invalid UR type."));
    }
    let seq = match third {
        None => None,
        Some(_) => {
            let (a, b) = second
                .unwrap_or_default()
                .split_once('-')
                .ok_or_else(|| qr("This QR code has invalid part numbers."))?;
            let a: u64 = a
                .parse()
                .map_err(|_| qr("This QR code has invalid part numbers."))?;
            let b: u64 = b
                .parse()
                .map_err(|_| qr("This QR code has invalid part numbers."))?;
            if a == 0 || b == 0 || b > MAX_TOKEN_LIST_PARTS {
                return Err(qr("This QR code claims too many parts."));
            }
            Some((a, b))
        }
    };
    Ok((ty, seq))
}

/// CRC-32/ISO-HDLC (the checksum BCR-2020-005 puts in every part header).
pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The fields of a fountain part header that Bunker checks itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PartHeader {
    msg_len: u64,
    checksum: u32,
}

/// Check the fountain part header before the `ur` crate sees it: the CBOR
/// sequence number must be the one in the UR text (and never 0, which the
/// `ur` crate would underflow on), the part count must match, and the sizes
/// must be the ones an encoder would choose.
fn check_part(
    cbor_bytes: &[u8],
    header_seq: u64,
    total: u64,
    limits: Limits,
) -> Result<PartHeader> {
    let v = cbor::decode(cbor_bytes).map_err(|_| qr("A QR frame is corrupt."))?;
    let Value::Array(items) = v else {
        return Err(qr("A QR frame is corrupt."));
    };
    let [Value::Uint(seq), Value::Uint(seq_len), Value::Uint(msg_len), Value::Uint(crc), Value::Bytes(data)] =
        items.as_slice()
    else {
        return Err(qr("A QR frame is corrupt."));
    };
    if *seq == 0 || *seq != header_seq {
        return Err(qr("A QR frame's part number does not match its header."));
    }
    let checksum = u32::try_from(*crc).map_err(|_| qr("A QR frame is corrupt."))?;
    let frag = data.len() as u64;
    if *seq_len != total || *seq_len > limits.parts {
        return Err(qr("A QR frame's part count does not match."));
    }
    if *msg_len == 0 || *msg_len > limits.message {
        return Err(qr("The QR message is too large."));
    }
    // Fragment length must be what the encoder would have chosen.
    if frag == 0 || frag * seq_len < *msg_len || frag * (seq_len - 1) >= *msg_len {
        return Err(qr("A QR frame's sizes are inconsistent."));
    }
    Ok(PartHeader {
        msg_len: *msg_len,
        checksum,
    })
}

impl UrDecoder {
    fn receive_inner(&self, frame: &str) -> Result<DecodeProgress> {
        let mut st = self
            .state
            .lock()
            .map_err(|_| BunkerError::internal("Decoder state poisoned."))?;
        if frame.len() > MAX_FRAME_CHARS {
            return Err(qr("This QR code is too large."));
        }
        let frame = frame.trim().to_ascii_lowercase();
        let (ty, seq) = parse_header(&frame)?;
        // Bytewords payload: lowercase letters, two per byte, at least the
        // 4-byte CRC. Checked here so the `ur` crate only sees sane input.
        let payload = frame.rsplit('/').next().unwrap_or_default();
        if payload.len() < 10
            || !payload.len().is_multiple_of(2)
            || !payload.bytes().all(|c| c.is_ascii_lowercase())
        {
            return Err(qr("This QR code is corrupt."));
        }
        let Some(limits) = limits_of(&ty) else {
            return Err(qr(&format!(
                "This QR code is a {ty}; Bunker reads only eth-sign-request codes from a wallet or website, \
                 and signed bunker-token-list codes."
            )));
        };
        if let Some((_, total)) = seq {
            if total > limits.parts {
                return Err(qr("This QR code claims too many parts."));
            }
        }
        if let Some(t) = &st.ur_type {
            if *t != ty {
                return Err(qr(
                    "This QR code belongs to a different request. Start the scan again.",
                ));
            }
        }
        if st.result.is_some() {
            return Ok(progress(&st, true));
        }
        match seq {
            None => {
                let (_, msg) =
                    ur::ur::decode(&frame).map_err(|_| qr("This QR code is corrupt."))?;
                if msg.len() as u64 > limits.message {
                    return Err(qr("The QR message is too large."));
                }
                st.ur_type = Some(ty);
                st.total = 1;
                st.frames = 1;
                st.result = Some(msg);
            }
            Some((seq_num, total)) => {
                if st.ur_type.is_some() && st.total != total {
                    return Err(qr(
                        "This QR code belongs to a different request. Start the scan again.",
                    ));
                }
                // The camera reads the same frame many times: ignore repeats.
                if st.seen.contains(&seq_num) {
                    return Ok(progress(&st, false));
                }
                if st.seen.len() as u64 >= total * 4 + 64 {
                    return Err(qr(
                        "Too many frames without completing; start the scan again.",
                    ));
                }
                let (_, part) = ur::ur::decode(&frame).map_err(|_| qr("A QR frame is corrupt."))?;
                let h = check_part(&part, seq_num, total, limits)?;
                if st.ur_type.is_some()
                    && (st.message_length != h.msg_len || st.checksum != h.checksum)
                {
                    return Err(qr(
                        "This QR code belongs to a different request. Start the scan again.",
                    ));
                }
                st.decoder.receive(&frame).map_err(|_| {
                    qr("A QR frame does not fit with the others. Start the scan again.")
                })?;
                st.ur_type = Some(ty);
                st.total = total;
                st.message_length = h.msg_len;
                st.checksum = h.checksum;
                st.seen.insert(seq_num);
                st.frames += 1;
                if st.decoder.complete() {
                    let msg = match st.decoder.message() {
                        Ok(Some(m)) => m,
                        Ok(None) => return Err(qr("The scanned QR message is incomplete.")),
                        Err(_) => {
                            *st = DecState::default();
                            return Err(qr("The scanned QR message is corrupt (bad padding). Start the scan again."));
                        }
                    };
                    // The fountain decoder does not check the message CRC.
                    if msg.len() as u64 != st.message_length || crc32(&msg) != st.checksum {
                        *st = DecState::default();
                        return Err(qr(
                            "The scanned QR message failed its checksum. Start the scan again.",
                        ));
                    }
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
        Self {
            state: Mutex::new(DecState::default()),
        }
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
        Some(ScannedUr {
            ur_type: st.ur_type.clone()?,
            cbor: st.result.clone()?,
        })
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
            return Ok(Self {
                state: Mutex::new(EncState::Single(s)),
                parts: 1,
            });
        }
        let enc = ur::Encoder::new(cbor, max, ur_type)
            .map_err(|_| BunkerError::internal("Could not encode the QR code."))?;
        let parts = enc.fragment_count() as u32;
        Ok(Self {
            state: Mutex::new(EncState::Multi(enc)),
            parts,
        })
    }
}

#[uniffi::export]
impl UrEncoder {
    /// Next QR string to display (lowercase UR; upper-case it for a denser
    /// alphanumeric QR if the QR library supports that).
    pub fn next_part(&self) -> Result<String> {
        let mut st = self
            .state
            .lock()
            .map_err(|_| BunkerError::internal("Encoder state poisoned."))?;
        match &mut *st {
            EncState::Single(s) => Ok(s.clone()),
            EncState::Multi(e) => e
                .next_part()
                .map_err(|_| BunkerError::internal("Could not encode the QR code.")),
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
            let p = dec
                .receive(enc.next_part().unwrap().to_uppercase())
                .unwrap();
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

    /// A multi-part request split into raw parts: (header seq, decoded CBOR fields).
    struct RawPart {
        seq: u64,
        seq_len: u64,
        msg_len: u64,
        crc: u64,
        data: Vec<u8>,
    }

    fn raw_parts(msg: &[u8], frag: usize, n: usize) -> (u64, Vec<RawPart>) {
        let mut enc = ur::Encoder::new(msg, frag, "eth-sign-request").unwrap();
        let total = enc.fragment_count() as u64;
        let parts = (0..n)
            .map(|_| {
                let (_, p) = ur::ur::decode(&enc.next_part().unwrap()).unwrap();
                let Value::Array(items) = cbor::decode(&p).unwrap() else { panic!() };
                let [Value::Uint(seq), Value::Uint(seq_len), Value::Uint(msg_len), Value::Uint(crc), Value::Bytes(data)] =
                    items.as_slice()
                else {
                    panic!()
                };
                RawPart { seq: *seq, seq_len: *seq_len, msg_len: *msg_len, crc: *crc, data: data.clone() }
            })
            .collect();
        (total, parts)
    }

    /// The UR text for a part, with the header numbers given separately.
    fn frame(p: &RawPart, header_seq: u64, header_total: u64) -> String {
        let mut w = cbor::Writer::new();
        w.array(5)
            .uint(p.seq)
            .uint(p.seq_len)
            .uint(p.msg_len)
            .uint(p.crc)
            .bytes(&p.data);
        format!(
            "ur:eth-sign-request/{header_seq}-{header_total}/{}",
            ur::bytewords::encode(&w.0, ur::bytewords::Style::Minimal)
        )
    }

    fn sample_message(len: usize) -> Vec<u8> {
        let mut w = cbor::Writer::new();
        w.bytes(&(0..len).map(|i| (i * 31 + 7) as u8).collect::<Vec<u8>>());
        w.0
    }

    #[test]
    fn crc32_check_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
        // The checksum the `ur` encoder writes into every part header.
        let msg = sample_message(300);
        let (_, parts) = raw_parts(&msg, 40, 1);
        assert_eq!(parts[0].crc, u64::from(crc32(&msg)));
    }

    /// Reviewer PoC `crc`: a fragment whose data was altered (bytewords CRC
    /// recomputed) used to complete into a different message.
    #[test]
    fn altered_fragment_fails_message_checksum() {
        let msg = sample_message(100);
        let (total, mut parts) = raw_parts(&msg, 40, 3);
        assert_eq!(total, 3);
        let last = parts[0].data.len() - 1;
        parts[0].data[last] ^= 1;
        let d = UrDecoder::new();
        assert!(!d.receive(frame(&parts[0], 1, total)).unwrap().complete);
        assert!(!d.receive(frame(&parts[1], 2, total)).unwrap().complete);
        let e = d.receive(frame(&parts[2], 3, total)).unwrap_err();
        assert!(e.message().contains("checksum"), "{e}");
        assert!(d.result().is_none());
        // The decoder was reset: the genuine parts now complete.
        let (_, good) = raw_parts(&msg, 40, 3);
        for (i, p) in good.iter().enumerate() {
            d.receive(frame(p, i as u64 + 1, total)).unwrap();
        }
        assert_eq!(d.result().unwrap().cbor, msg);
    }

    /// Reviewer PoC `seq0`: a CBOR sequence number of 0 (the `ur` crate
    /// computes `seq - 1`), and any CBOR seq that is not the header's.
    #[test]
    fn part_sequence_must_match_header() {
        let msg = sample_message(100);
        let (total, mut parts) = raw_parts(&msg, 40, 2);
        parts[0].seq = 0;
        let e = UrDecoder::new()
            .receive(frame(&parts[0], 1, total))
            .unwrap_err();
        assert!(e.message().contains("part number"), "{e}");
        // Header says 2, CBOR says 1.
        parts[0].seq = 1;
        assert!(UrDecoder::new()
            .receive(frame(&parts[0], 2, total))
            .is_err());
        // A fountain part (seq > total) whose header claims a pure fragment.
        let (_, more) = raw_parts(&msg, 40, 5);
        assert!(UrDecoder::new().receive(frame(&more[4], 1, total)).is_err());
        assert!(UrDecoder::new().receive(frame(&more[4], 5, total)).is_ok());
    }

    #[test]
    fn header_fields_must_not_change_mid_scan() {
        let msg = sample_message(100);
        let (total, parts) = raw_parts(&msg, 40, 3);
        let tweak = |f: &dyn Fn(&mut RawPart)| {
            let d = UrDecoder::new();
            d.receive(frame(&parts[0], 1, total)).unwrap();
            let mut p = RawPart {
                data: parts[1].data.clone(),
                ..parts[1]
            };
            f(&mut p);
            d.receive(frame(&p, 2, total))
        };
        assert!(tweak(&|_| {}).is_ok());
        assert!(tweak(&|p| p.crc ^= 1).is_err());
        assert!(tweak(&|p| p.msg_len -= 1).is_err());
        assert!(tweak(&|p| p.seq_len += 1).is_err());
        assert!(tweak(&|p| p.crc = u64::from(u32::MAX) + 1).is_err());
    }

    /// Structured fuzz below the bytewords CRC: mutate decoded part fields,
    /// re-encode and feed. Runs under `cargo test` (debug assertions on), so
    /// any overflow or assert inside the `ur` crate fails the test. A message
    /// that completes must be the one that was sent.
    #[test]
    fn fuzz_part_fields() {
        let mut s: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut rnd = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        for round in 0..400 {
            let msg = sample_message(20 + (rnd() % 300) as usize);
            let frag = 10 + (rnd() % 60) as usize;
            let (total, mut parts) =
                raw_parts(&msg, frag, (total_hint(msg.len(), frag) * 3).max(4));
            let d = UrDecoder::new();
            for p in parts.iter_mut() {
                let mut header_seq = p.seq;
                let mut header_total = total;
                if rnd() % 4 == 0 {
                    match rnd() % 9 {
                        0 => p.seq = rnd() % 4,
                        1 => p.seq_len = rnd() % (total + 2),
                        2 => p.msg_len = rnd() % (msg.len() as u64 + 2),
                        3 => p.crc = rnd() % (1 << 33),
                        4 => {
                            let i = (rnd() as usize) % p.data.len();
                            p.data[i] ^= 1 << (rnd() % 8);
                        }
                        5 => {
                            p.data.pop();
                        }
                        6 => p.data.push(rnd() as u8),
                        7 => header_seq = rnd() % 4,
                        _ => header_total = rnd() % (total + 2),
                    }
                }
                let _ = d.receive(frame(p, header_seq, header_total));
                if let Some(r) = d.result() {
                    assert_eq!(r.cbor, msg, "round {round}");
                }
            }
        }
    }

    fn total_hint(len: usize, frag: usize) -> usize {
        len.div_ceil(frag).max(1)
    }

    #[test]
    fn refusals() {
        let dec = UrDecoder::new();
        assert!(dec.receive("hello".into()).is_err());
        assert!(dec.receive("ur:crypto-psbt/aeaeae".into()).is_err());
        assert!(dec
            .receive("ur:eth-sign-request/1-99999/lpad".into())
            .is_err());
        // Each type has its own part limit.
        assert!(UrDecoder::new()
            .receive("ur:eth-sign-request/1-1025/lpadaobbcyjpldfdlf".into())
            .unwrap_err()
            .message()
            .contains("too many parts"));
        let e = UrDecoder::new()
            .receive("ur:bunker-token-list/1-2049/lpadaobbcyjpldfdlf".into())
            .unwrap_err();
        assert!(e.message().contains("too many parts"));
        assert!(dec.receive("x".repeat(MAX_FRAME_CHARS + 1)).is_err());
    }
}
