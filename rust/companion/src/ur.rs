//! Uniform Resources: the text inside each QR code.

use crate::Error;

/// Turns a message into the strings to show. A short message is one QR code;
/// a long one is an endless fountain of parts, shown in a loop.
pub struct Encoder {
    single: Option<String>,
    multi: Option<::ur::Encoder<'static>>,
    parts: usize,
}

impl Encoder {
    pub fn new(cbor: &[u8], ur_type: &'static str, max_fragment_len: usize) -> Result<Self, Error> {
        let max = max_fragment_len.clamp(10, 2000);
        if cbor.len() <= max {
            return Ok(Self {
                single: Some(::ur::ur::encode(cbor, &::ur::ur::Type::Custom(ur_type))),
                multi: None,
                parts: 1,
            });
        }
        let enc = ::ur::Encoder::new(cbor, max, ur_type)
            .map_err(|_| Error::Invalid("the request could not be encoded"))?;
        Ok(Self {
            parts: enc.fragment_count(),
            single: None,
            multi: Some(enc),
        })
    }
    /// 1 means a single still QR code.
    pub fn part_count(&self) -> usize {
        self.parts
    }
    /// The next string to show, upper-cased: QR codes pack capitals tighter.
    pub fn next_part(&mut self) -> Result<String, Error> {
        let s = match (&self.single, &mut self.multi) {
            (Some(s), _) => s.clone(),
            (None, Some(e)) => e
                .next_part()
                .map_err(|_| Error::Invalid("the request could not be encoded"))?,
            _ => unreachable!(),
        };
        Ok(s.to_ascii_uppercase())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub complete: bool,
    pub ur_type: String,
    pub received: usize,
}

/// Longest frame a camera read may be, and the most distinct frames one scan may take.
const MAX_FRAME: usize = 4096;
const MAX_FRAMES: usize = 4096;
const MAX_MESSAGE: usize = 64 * 1024;

/// Collects scanned frames until the message is whole. Feed it every camera
/// read: repeats are ignored. It takes only the type it was made for.
pub struct Decoder {
    want: &'static str,
    inner: ::ur::Decoder,
    seen: std::collections::HashSet<String>,
    message: Option<Vec<u8>>,
}

impl Decoder {
    pub fn new(want: &'static str) -> Self {
        Self {
            want,
            inner: ::ur::Decoder::default(),
            seen: Default::default(),
            message: None,
        }
    }

    pub fn receive(&mut self, frame: &str) -> Result<Progress, Error> {
        let done = |s: &Self| Progress {
            complete: s.message.is_some(),
            ur_type: s.want.into(),
            received: s.seen.len(),
        };
        if self.message.is_some() {
            return Ok(done(self));
        }
        if frame.len() > MAX_FRAME || !frame.is_ascii() {
            return Err(Error::Malformed("this is not a Bunker QR code"));
        }
        let frame = frame.trim().to_ascii_lowercase();
        let rest = frame
            .strip_prefix("ur:")
            .ok_or(Error::Malformed("this is not a Bunker QR code"))?;
        let segments: Vec<&str> = rest.split('/').collect();
        if segments[0] != self.want {
            return Err(Error::Unexpected(format!(
                "this is a {} code; expected {}",
                segments[0], self.want
            )));
        }
        if !self.seen.insert(frame.clone()) {
            return Ok(done(self));
        }
        if self.seen.len() > MAX_FRAMES {
            return Err(Error::Malformed("too many frames; start the scan again"));
        }
        match segments.len() {
            2 => {
                let (_, bytes) = ::ur::ur::decode(&frame)
                    .map_err(|_| Error::Malformed("the QR code is damaged"))?;
                self.message = Some(bytes);
            }
            3 => {
                self.inner.receive(&frame).map_err(|_| {
                    Error::Malformed("the QR code is damaged or belongs to another message")
                })?;
                if self.inner.complete() {
                    self.message = self
                        .inner
                        .message()
                        .map_err(|_| Error::Malformed("the QR codes do not add up to a message"))?;
                }
            }
            _ => return Err(Error::Malformed("this is not a Bunker QR code")),
        }
        if self.message.as_ref().is_some_and(|m| m.len() > MAX_MESSAGE) {
            self.message = None;
            return Err(Error::Malformed("the message is too large"));
        }
        Ok(done(self))
    }

    /// The whole message, once complete.
    pub fn message(&self) -> Option<&[u8]> {
        self.message.as_deref()
    }
}
