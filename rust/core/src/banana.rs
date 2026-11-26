//! Banana Split restore: printed QR shares of an encrypted BIP39 phrase,
//! made with Parity's Banana Split (https://bs.parity.io).
//!
//! Each QR code holds plain JSON text, not a UR:
//!
//! ```text
//! {"v":1,"t":"<title>","r":<shares required>,"d":"8<base64: share id byte, share bytes>","n":"<base64 24-byte nonce>"}
//! ```
//!
//! (Shares without "v" carry hex instead of base64.) Combining and
//! decryption (scrypt from the passphrase and the title's SHA-512,
//! XSalsa20-Poly1305) are done by `banana_recovery` (Apache-2.0, Parity).
//!
//! That crate trusts its input in places (a zero share id or a nonce of the
//! wrong length panics, and the release build aborts on panic), so every
//! code is checked here first, strictly, before the crate sees it.

use std::sync::Mutex;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use zeroize::Zeroizing;

use crate::error::{BunkerError, Result};
use crate::wallet::{RecoveredWallet, WalletSecret};

/// Longest QR text accepted as a share.
pub const MAX_SHARE_CHARS: usize = 2048;
/// Longest title (it is shown on screen and salts the key).
pub const MAX_TITLE_CHARS: usize = 256;
/// Largest share body: a 24-word phrase needs about 240 bytes.
const MAX_BODY_BYTES: usize = 1024;
const NONCE_BYTES: usize = 24;

fn not_a_share() -> BunkerError {
    BunkerError::qr("This QR code is not a Banana Split share.")
}

/// Strict checks on a share's JSON, with the same JSON parser the crate
/// uses (so duplicate keys or odd numbers cannot be read one way here and
/// another way there).
fn check_share(text: &str) -> Result<()> {
    if text.len() > MAX_SHARE_CHARS {
        return Err(not_a_share());
    }
    let v = json::parse(text).map_err(|_| not_a_share())?;
    if !v.is_object()
        || v.entries()
            .any(|(k, _)| !matches!(k, "v" | "t" | "r" | "d" | "n"))
    {
        return Err(not_a_share());
    }
    let hex_body = if v["v"].is_null() {
        true
    } else if v["v"].is_number() && v["v"].as_u64() == Some(1) {
        false
    } else {
        return Err(BunkerError::qr(
            "This Banana Split share is from a version Bunker does not know.",
        ));
    };
    let title = v["t"].as_str().ok_or_else(not_a_share)?;
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(not_a_share());
    }
    if !v["r"].is_number() || !matches!(v["r"].as_u64(), Some(2..=255)) {
        return Err(not_a_share());
    }
    let nonce = v["n"].as_str().ok_or_else(not_a_share)?;
    if BASE64.decode(nonce).map(|n| n.len()) != Ok(NONCE_BYTES) {
        return Err(not_a_share());
    }
    let data = v["d"].as_str().ok_or_else(not_a_share)?;
    // First character: field size in bits (radix 36). Banana Split uses 8.
    let body = data.strip_prefix('8').ok_or_else(not_a_share)?;
    let body = Zeroizing::new(if hex_body {
        decode_hex(body).ok_or_else(not_a_share)?
    } else {
        BASE64.decode(body).map_err(|_| not_a_share())?
    });
    // Share id (one byte, 1..=255), then at least one byte of share data.
    if body.len() < 2 || body.len() > MAX_BODY_BYTES || body[0] == 0 {
        return Err(not_a_share());
    }
    Ok(())
}

/// The share's title for the screen: control characters dropped.
fn share_title(share: &banana_recovery::Share) -> String {
    share.title().chars().filter(|c| !c.is_control()).collect()
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BananaProgress {
    /// The backup's title, as printed on the shares.
    pub title: String,
    /// Distinct shares scanned.
    pub have: u32,
    /// Shares needed.
    pub need: u32,
    /// Enough shares: ask for the passphrase and recover.
    pub complete: bool,
}

struct State {
    set: banana_recovery::ShareSet,
    title: String,
    need: u8,
    /// Distinct share texts accepted, to tell a re-read from a new share.
    seen: Vec<Zeroizing<String>>,
}

/// Collects scanned Banana Split shares (one backup at a time) and recovers
/// the phrase. Feed it every QR text the camera reads on the Banana Split
/// screen; anything else is refused.
#[derive(uniffi::Object, Default)]
pub struct BananaRestore {
    state: Mutex<Option<State>>,
}

impl BananaRestore {
    fn state(&self) -> std::sync::MutexGuard<'_, Option<State>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn progress(s: &State) -> BananaProgress {
    let have = s.seen.len() as u32;
    let need = u32::from(s.need);
    BananaProgress {
        title: s.title.clone(),
        have: have.min(need),
        need,
        complete: have >= need,
    }
}

#[uniffi::export]
impl BananaRestore {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one scanned QR text. Re-reads of a share already scanned are
    /// ignored. A share of another backup (title, nonce or threshold
    /// differ) is refused; [`BananaRestore::reset`] starts over.
    pub fn add_qr(&self, text: String) -> Result<BananaProgress> {
        let text = Zeroizing::new(text);
        check_share(&text)?;
        let mut guard = self.state();
        if let Some(s) = guard.as_ref() {
            if s.seen.iter().any(|t| **t == *text) || s.seen.len() >= s.need as usize {
                return Ok(progress(s));
            }
        }
        let share =
            banana_recovery::Share::new(text.as_bytes().to_vec()).map_err(|_| not_a_share())?;
        let need = u8::try_from(share.required_shards())
            .ok()
            .filter(|r| *r >= 2)
            .ok_or_else(not_a_share)?;
        let title = share_title(&share);
        match guard.as_mut() {
            None => {
                *guard = Some(State {
                    set: banana_recovery::ShareSet::init(share),
                    title,
                    need,
                    seen: vec![text],
                });
            }
            Some(s) => {
                use banana_recovery::Error as E;
                match s.set.try_add_share(share) {
                    Ok(()) => s.seen.push(text),
                    // The same share id again, read from another rendering: not new.
                    Err(E::ShareAlreadyInSet) => {}
                    Err(
                        E::ShareTitleDifferent
                        | E::ShareNonceDifferent
                        | E::ShareRequiredShardsDifferent
                        | E::ShareVersionDifferent,
                    ) => {
                        return Err(BunkerError::qr(format!(
                            "This share is from another Banana Split backup, not \"{}\".",
                            s.title
                        )))
                    }
                    Err(_) => {
                        return Err(BunkerError::qr(
                            "This share does not fit the others; it may be damaged.",
                        ))
                    }
                }
            }
        }
        Ok(progress(guard.as_ref().expect("set above")))
    }

    pub fn progress(&self) -> Option<BananaProgress> {
        self.state().as_ref().map(progress)
    }

    pub fn reset(&self) {
        *self.state() = None;
    }

    /// Decrypt the combined shares with the passphrase written on them and
    /// check that the secret is an English BIP39 phrase. Returns a BIP39
    /// wallet marked as restored from Banana Split.
    pub fn recover(&self, passphrase: String) -> Result<RecoveredWallet> {
        let passphrase = Zeroizing::new(passphrase);
        let guard = self.state();
        let s = guard
            .as_ref()
            .filter(|s| progress(s).complete)
            .ok_or_else(|| BunkerError::InvalidMnemonic {
                message: "Not enough shares scanned yet.".into(),
            })?;
        // Exactly as typed; a stray space at either end is forgiven on a second try.
        let mut attempt = s.set.recover_with_passphrase(&passphrase);
        if attempt.is_err() && passphrase.trim() != passphrase.as_str() {
            attempt = s.set.recover_with_passphrase(passphrase.trim());
        }
        let phrase = Zeroizing::new(attempt.map_err(|_| BunkerError::InvalidMnemonic {
            message: "Wrong passphrase, or the shares do not belong together.".into(),
        })?);
        let w = WalletSecret::bip39(&phrase, true).map_err(|_| BunkerError::InvalidMnemonic {
            message: "The backup decrypted, but it does not hold an English BIP39 recovery phrase, so Bunker cannot \
                      use it."
                .into(),
        })?;
        RecoveredWallet::of(&w)
    }
}
