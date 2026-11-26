//! SLIP-39 Shamir backups: share mnemonics, the RS1024 checksum, GF(256)
//! secret sharing with a digest, the Feistel encryption of the master
//! secret, and the two-level (group, member) scheme.
//!
//! Written from the SLIP-0039 specification
//! (https://github.com/satoshilabs/slips/blob/master/slip-0039.md), with
//! trezor/python-shamir-mnemonic (MIT) as the reference for behaviour on
//! invalid input. The word list and the test vectors come from that
//! repository; see NOTICE.
//!
//! The decrypted master secret is the BIP32 master seed (SLIP-39, "BIP-32
//! wallets").

use std::collections::BTreeMap;
use std::sync::OnceLock;

use hmac::{Hmac, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::error::{BunkerError, Result};

const RADIX_BITS: usize = 10;
const ID_BITS: u32 = 15;
const ID_EXP_WORDS: usize = 2;
const CHECKSUM_WORDS: usize = 3;
/// Words that are not the share value: id/ext/e (2), group and member
/// parameters (2), checksum (3).
const METADATA_WORDS: usize = ID_EXP_WORDS + 2 + CHECKSUM_WORDS;
const MIN_STRENGTH_BYTES: usize = 16;
/// 4 + 13 value words (128 bits) + 3.
pub const MIN_WORDS: usize = 20;
/// Longest share Bunker reads: a 512-bit master secret (59 words).
pub const MAX_WORDS: usize = 59;
pub const MAX_SHARE_COUNT: u8 = 16;
const DIGEST_LEN: usize = 4;
const SECRET_INDEX: u8 = 255;
const DIGEST_INDEX: u8 = 254;
const BASE_ITERATIONS: u32 = 10_000;
const ROUNDS: u8 = 4;
const CS_ORIG: &[u8] = b"shamir";
const CS_EXTENDABLE: &[u8] = b"shamir_extendable";

/// Iteration exponent for new backups: 20000 PBKDF2 iterations in total,
/// what Trezor uses.
pub const NEW_ITERATION_EXPONENT: u8 = 1;

/// Extendable backup flag for new backups: off. SLIP-0039 now says new
/// shares SHOULD set it, but firmware written before the flag existed
/// checks every share with the "shamir" checksum and reads a 5-bit
/// iteration exponent, so it rejects ext = 1 shares. With ext = 0 the
/// identifier salts the encryption; Bunker never makes a second share set
/// for the same secret, which is what the spec asks of ext = 0 backups.
/// Restore accepts both values.
pub const NEW_EXTENDABLE: bool = false;

/// The SLIP-39 word list (1024 words, sorted, unique in their first four letters).
pub fn words() -> &'static [&'static str] {
    static WORDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| {
        include_str!("slip39_wordlist.txt")
            .lines()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .collect()
    })
}

fn word_index(w: &str) -> Option<u16> {
    words().binary_search(&w).ok().map(|i| i as u16)
}

fn invalid(m: impl Into<String>) -> BunkerError {
    BunkerError::InvalidMnemonic { message: m.into() }
}

// ---- RS1024 -----------------------------------------------------------------------

fn polymod(values: impl IntoIterator<Item = u32>) -> u32 {
    const GEN: [u32; 10] = [
        0xE0E040, 0x1C1C080, 0x3838100, 0x7070200, 0xE0E0009, 0x1C0C2412, 0x38086C24, 0x3090FC48,
        0x21B1F890, 0x3F3F120,
    ];
    let mut chk: u32 = 1;
    for v in values {
        let b = chk >> 20;
        chk = ((chk & 0xFFFFF) << 10) ^ v;
        for (i, g) in GEN.iter().enumerate() {
            if (b >> i) & 1 == 1 {
                chk ^= g;
            }
        }
    }
    chk
}

fn customization(extendable: bool) -> &'static [u8] {
    if extendable {
        CS_EXTENDABLE
    } else {
        CS_ORIG
    }
}

fn create_checksum(data: &[u16], extendable: bool) -> [u16; 3] {
    let cs = customization(extendable).iter().map(|&b| u32::from(b));
    let values = cs
        .chain(data.iter().map(|&d| u32::from(d)))
        .chain([0, 0, 0]);
    let pm = polymod(values) ^ 1;
    [
        ((pm >> 20) & 1023) as u16,
        ((pm >> 10) & 1023) as u16,
        (pm & 1023) as u16,
    ]
}

fn verify_checksum(data: &[u16], extendable: bool) -> bool {
    let cs = customization(extendable).iter().map(|&b| u32::from(b));
    polymod(cs.chain(data.iter().map(|&d| u32::from(d)))) == 1
}

// ---- GF(256) ----------------------------------------------------------------------

/// exp and log tables for GF(256) with x^8 + x^4 + x^3 + x + 1, generator x + 1.
const fn tables() -> ([u8; 255], [u8; 256]) {
    let mut exp = [0u8; 255];
    let mut log = [0u8; 256];
    let mut poly: u16 = 1;
    let mut i = 0;
    while i < 255 {
        exp[i] = poly as u8;
        log[poly as usize] = i as u8;
        poly = (poly << 1) ^ poly;
        if poly & 0x100 != 0 {
            poly ^= 0x11B;
        }
        i += 1;
    }
    (exp, log)
}

const EXP: [u8; 255] = tables().0;
const LOG: [u8; 256] = tables().1;

/// f(x) from the points (x_i, f(x_i)), bytewise.
fn interpolate(shares: &[(u8, &[u8])], x: u8) -> Result<Zeroizing<Vec<u8>>> {
    for (i, a) in shares.iter().enumerate() {
        if shares[..i].iter().any(|b| b.0 == a.0) {
            return Err(invalid(
                "Invalid set of shares: two shares have the same index.",
            ));
        }
    }
    let len = shares
        .first()
        .map(|s| s.1.len())
        .ok_or_else(|| invalid("No shares."))?;
    if shares.iter().any(|s| s.1.len() != len) {
        return Err(invalid(
            "Invalid set of shares: the share values have different lengths.",
        ));
    }
    if let Some(s) = shares.iter().find(|s| s.0 == x) {
        return Ok(Zeroizing::new(s.1.to_vec()));
    }
    let log_prod: i64 = shares
        .iter()
        .map(|s| i64::from(LOG[(s.0 ^ x) as usize]))
        .sum();
    let mut out = Zeroizing::new(vec![0u8; len]);
    for s in shares {
        let others: i64 = shares
            .iter()
            .map(|o| i64::from(LOG[(s.0 ^ o.0) as usize]))
            .sum();
        let basis = (log_prod - i64::from(LOG[(s.0 ^ x) as usize]) - others).rem_euclid(255);
        for (o, &y) in out.iter_mut().zip(s.1) {
            if y != 0 {
                *o ^= EXP[((i64::from(LOG[y as usize]) + basis) % 255) as usize];
            }
        }
    }
    Ok(out)
}

fn digest(random: &[u8], secret: &[u8]) -> [u8; DIGEST_LEN] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(random).expect("HMAC takes any key length");
    mac.update(secret);
    let full = mac.finalize().into_bytes();
    let mut d = [0u8; DIGEST_LEN];
    d.copy_from_slice(&full[..DIGEST_LEN]);
    d
}

fn random_bytes(n: usize) -> Result<Zeroizing<Vec<u8>>> {
    let mut b = Zeroizing::new(vec![0u8; n]);
    getrandom::getrandom(&mut b)
        .map_err(|_| BunkerError::internal("The phone did not provide randomness."))?;
    Ok(b)
}

type RawShares = Vec<(u8, Zeroizing<Vec<u8>>)>;

fn split_secret(threshold: u8, count: u8, secret: &[u8]) -> Result<RawShares> {
    if threshold == 0 || threshold > count || count > MAX_SHARE_COUNT {
        return Err(BunkerError::internal("Invalid share threshold or count."));
    }
    if threshold == 1 {
        return Ok((0..count)
            .map(|i| (i, Zeroizing::new(secret.to_vec())))
            .collect());
    }
    let random_count = threshold - 2;
    let mut shares: RawShares = Vec::with_capacity(count as usize);
    for i in 0..random_count {
        shares.push((i, random_bytes(secret.len())?));
    }
    let random_part = random_bytes(secret.len() - DIGEST_LEN)?;
    let mut digest_share = Zeroizing::new(digest(&random_part, secret).to_vec());
    digest_share.extend_from_slice(&random_part);
    let mut base: Vec<(u8, &[u8])> = shares.iter().map(|(i, v)| (*i, &v[..])).collect();
    base.push((DIGEST_INDEX, &digest_share));
    base.push((SECRET_INDEX, secret));
    let mut rest = Vec::new();
    for i in random_count..count {
        rest.push((i, interpolate(&base, i)?));
    }
    shares.extend(rest);
    Ok(shares)
}

fn recover_secret(threshold: u8, shares: &[(u8, &[u8])]) -> Result<Zeroizing<Vec<u8>>> {
    if threshold == 1 {
        let first = shares.first().ok_or_else(|| invalid("No shares."))?;
        return Ok(Zeroizing::new(first.1.to_vec()));
    }
    let secret = interpolate(shares, SECRET_INDEX)?;
    let digest_share = interpolate(shares, DIGEST_INDEX)?;
    if digest_share.len() < DIGEST_LEN
        || digest_share[..DIGEST_LEN] != digest(&digest_share[DIGEST_LEN..], &secret)
    {
        return Err(invalid("These shares do not combine: the digest of the secret is wrong. One of them is from another backup or was typed wrongly."));
    }
    Ok(secret)
}

// ---- encryption -------------------------------------------------------------------

/// SLIP-39 passphrases are printable ASCII (32..=126).
pub fn check_passphrase(p: &str) -> Result<()> {
    if p.bytes().all(|b| (32..=126).contains(&b)) {
        Ok(())
    } else {
        Err(invalid("A SLIP-39 passphrase may contain only printable ASCII characters (letters, digits, space and punctuation)."))
    }
}

fn feistel(
    input: &[u8],
    passphrase: &[u8],
    e: u8,
    identifier: u16,
    extendable: bool,
    decrypt: bool,
) -> Result<Zeroizing<Vec<u8>>> {
    if input.len() < MIN_STRENGTH_BYTES || !input.len().is_multiple_of(2) {
        return Err(invalid(
            "The master secret must be at least 16 bytes and an even number of bytes.",
        ));
    }
    if e > 15 {
        return Err(invalid("The iteration exponent is out of range."));
    }
    let half = input.len() / 2;
    let mut l = Zeroizing::new(input[..half].to_vec());
    let mut r = Zeroizing::new(input[half..].to_vec());
    let mut salt = Vec::new();
    if !extendable {
        salt.extend_from_slice(CS_ORIG);
        salt.extend_from_slice(&identifier.to_be_bytes());
    }
    let iterations = (BASE_ITERATIONS << e) / u32::from(ROUNDS);
    let mut password = Zeroizing::new(Vec::with_capacity(passphrase.len() + 1));
    for k in 0..ROUNDS {
        let i = if decrypt { ROUNDS - 1 - k } else { k };
        password.clear();
        password.push(i);
        password.extend_from_slice(passphrase);
        let mut round_salt = salt.clone();
        round_salt.extend_from_slice(&r);
        let mut f = Zeroizing::new(vec![0u8; r.len()]);
        pbkdf2::pbkdf2_hmac::<Sha256>(&password, &round_salt, iterations, &mut f);
        let new_r: Zeroizing<Vec<u8>> =
            Zeroizing::new(l.iter().zip(f.iter()).map(|(a, b)| a ^ b).collect());
        l = r;
        r = new_r;
    }
    let mut out = Zeroizing::new(Vec::with_capacity(input.len()));
    out.extend_from_slice(&r);
    out.extend_from_slice(&l);
    Ok(out)
}

pub fn encrypt(
    ms: &[u8],
    passphrase: &str,
    e: u8,
    identifier: u16,
    extendable: bool,
) -> Result<Zeroizing<Vec<u8>>> {
    check_passphrase(passphrase)?;
    feistel(ms, passphrase.as_bytes(), e, identifier, extendable, false)
}

pub fn decrypt(
    ems: &[u8],
    passphrase: &str,
    e: u8,
    identifier: u16,
    extendable: bool,
) -> Result<Zeroizing<Vec<u8>>> {
    check_passphrase(passphrase)?;
    feistel(ems, passphrase.as_bytes(), e, identifier, extendable, true)
}

// ---- shares -----------------------------------------------------------------------

/// One decoded share mnemonic.
#[derive(Clone, PartialEq, Eq)]
pub struct Share {
    pub identifier: u16,
    pub extendable: bool,
    pub iteration_exponent: u8,
    pub group_index: u8,
    pub group_threshold: u8,
    pub group_count: u8,
    pub member_index: u8,
    pub member_threshold: u8,
    pub value: Zeroizing<Vec<u8>>,
}

impl std::fmt::Debug for Share {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Share")
            .field("identifier", &self.identifier)
            .field("group_index", &self.group_index)
            .field("member_index", &self.member_index)
            .finish_non_exhaustive()
    }
}

/// Parameters every share of one backup has in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Common {
    pub identifier: u16,
    pub extendable: bool,
    pub iteration_exponent: u8,
    pub group_threshold: u8,
    pub group_count: u8,
    pub value_len: usize,
}

impl Share {
    pub fn common(&self) -> Common {
        Common {
            identifier: self.identifier,
            extendable: self.extendable,
            iteration_exponent: self.iteration_exponent,
            group_threshold: self.group_threshold,
            group_count: self.group_count,
            value_len: self.value.len(),
        }
    }

    /// Words per share for a value of `value_len` bytes.
    pub fn word_count(value_len: usize) -> usize {
        METADATA_WORDS + (value_len * 8).div_ceil(RADIX_BITS)
    }

    fn indices(&self) -> Zeroizing<Vec<u16>> {
        let mut out = Zeroizing::new(Vec::with_capacity(Self::word_count(self.value.len())));
        let id_exp = (u32::from(self.identifier) << 5)
            | (u32::from(self.extendable) << 4)
            | u32::from(self.iteration_exponent);
        out.push((id_exp >> 10) as u16);
        out.push((id_exp & 1023) as u16);
        let params = (u32::from(self.group_index) << 16)
            | (u32::from(self.group_threshold - 1) << 12)
            | (u32::from(self.group_count - 1) << 8)
            | (u32::from(self.member_index) << 4)
            | u32::from(self.member_threshold - 1);
        out.push((params >> 10) as u16);
        out.push((params & 1023) as u16);
        // The value, big endian, left-padded with zero bits to whole words.
        let value_words = (self.value.len() * 8).div_ceil(RADIX_BITS);
        let padding = value_words * RADIX_BITS - self.value.len() * 8;
        let bit = |n: usize| -> u16 {
            if n < padding {
                0
            } else {
                let k = n - padding;
                u16::from((self.value[k / 8] >> (7 - k % 8)) & 1)
            }
        };
        for w in 0..value_words {
            let mut v = 0u16;
            for b in 0..RADIX_BITS {
                v = (v << 1) | bit(w * RADIX_BITS + b);
            }
            out.push(v);
        }
        let checksum = create_checksum(&out, self.extendable);
        out.extend_from_slice(&checksum);
        out
    }

    /// The share as space-separated words.
    pub fn mnemonic(&self) -> Zeroizing<String> {
        let w = words();
        let mut s = Zeroizing::new(String::new());
        for (i, &idx) in self.indices().iter().enumerate() {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(w[idx as usize]);
        }
        s
    }

    /// Parse a typed share: case and extra whitespace are forgiven.
    pub fn parse(text: &str) -> Result<Share> {
        let mut idx = Zeroizing::new(Vec::new());
        for (n, w) in text.split_whitespace().enumerate() {
            if n >= MAX_WORDS {
                return Err(invalid(format!(
                    "A SLIP-39 share Bunker can read has at most {MAX_WORDS} words."
                )));
            }
            let lower = Zeroizing::new(w.to_ascii_lowercase());
            match word_index(&lower) {
                Some(i) => idx.push(i),
                None => {
                    return Err(invalid(format!(
                        "Word {} is not in the SLIP-39 word list.",
                        n + 1
                    )))
                }
            }
        }
        Self::from_indices(&idx)
    }

    fn from_indices(idx: &[u16]) -> Result<Share> {
        let n = idx.len();
        if n < MIN_WORDS {
            return Err(invalid(format!(
                "A SLIP-39 share has at least {MIN_WORDS} words; this one has {n}."
            )));
        }
        let value_words = n - METADATA_WORDS;
        let padding = (RADIX_BITS * value_words) % 16;
        if padding > 8 {
            return Err(invalid(format!(
                "A SLIP-39 share cannot have {n} words (usual lengths: 20 or 33)."
            )));
        }
        let id_exp = (u32::from(idx[0]) << 10) | u32::from(idx[1]);
        let identifier = (id_exp >> 5) as u16;
        let extendable = (id_exp >> 4) & 1 == 1;
        let iteration_exponent = (id_exp & 15) as u8;
        if !verify_checksum(idx, extendable) {
            return Err(invalid(
                "The share's checksum is wrong: a word is wrong or missing, or two are swapped.",
            ));
        }
        let params = (u32::from(idx[2]) << 10) | u32::from(idx[3]);
        let nib = |shift: u32| ((params >> shift) & 15) as u8;
        let (group_index, group_threshold, group_count, member_index, member_threshold) =
            (nib(16), nib(12) + 1, nib(8) + 1, nib(4), nib(0) + 1);
        if group_threshold > group_count {
            return Err(invalid(
                "Invalid share: its group threshold is greater than its group count.",
            ));
        }
        if group_index >= group_count {
            return Err(invalid(
                "Invalid share: its group index is not below its group count.",
            ));
        }
        // Value bits: `padding` leading zero bits, then the value.
        let total_bits = value_words * RADIX_BITS;
        let get_bit = |k: usize| (idx[4 + k / RADIX_BITS] >> (RADIX_BITS - 1 - k % RADIX_BITS)) & 1;
        if (0..padding).any(|k| get_bit(k) != 0) {
            return Err(invalid(
                "The share's padding is invalid; the share is damaged.",
            ));
        }
        let len = (total_bits - padding) / 8;
        let mut value = Zeroizing::new(vec![0u8; len]);
        for k in 0..len * 8 {
            value[k / 8] |= (get_bit(padding + k) as u8) << (7 - k % 8);
        }
        if len < MIN_STRENGTH_BYTES || !len.is_multiple_of(2) {
            return Err(invalid(
                "Invalid share: the master secret length is not supported.",
            ));
        }
        Ok(Share {
            identifier,
            extendable,
            iteration_exponent,
            group_index,
            group_threshold,
            group_count,
            member_index,
            member_threshold,
            value,
        })
    }

    /// The share's first words, which every share of the backup has in
    /// common (identifier and iteration exponent).
    pub fn prefix(&self) -> String {
        let idx = self.indices();
        format!("{} {}", words()[idx[0] as usize], words()[idx[1] as usize])
    }
}

/// The encrypted master secret and what decrypting it needs besides the passphrase.
pub struct Ems {
    pub identifier: u16,
    pub extendable: bool,
    pub iteration_exponent: u8,
    pub group_threshold: u8,
    pub group_count: u8,
    pub ciphertext: Zeroizing<Vec<u8>>,
}

impl Ems {
    pub fn decrypt(&self, passphrase: &str) -> Result<Zeroizing<Vec<u8>>> {
        decrypt(
            &self.ciphertext,
            passphrase,
            self.iteration_exponent,
            self.identifier,
            self.extendable,
        )
    }
}

/// Split `ems` (already encrypted) into groups of shares. `groups` holds
/// (member threshold, member count) per group.
pub fn split_ems(group_threshold: u8, groups: &[(u8, u8)], ems: &Ems) -> Result<Vec<Vec<Share>>> {
    if ems.ciphertext.len() < MIN_STRENGTH_BYTES
        || ems.identifier >= 1 << ID_BITS
        || ems.iteration_exponent > 15
    {
        return Err(BunkerError::internal("Invalid master secret parameters."));
    }
    if group_threshold as usize > groups.len() || groups.len() > MAX_SHARE_COUNT as usize {
        return Err(BunkerError::internal("Invalid group threshold."));
    }
    if groups.iter().any(|&(t, n)| t == 1 && n > 1) {
        return Err(BunkerError::internal(
            "Multiple shares with threshold 1 are not allowed.",
        ));
    }
    let group_shares = split_secret(group_threshold, groups.len() as u8, &ems.ciphertext)?;
    let mut out = Vec::new();
    for (&(mt, mc), (gi, gs)) in groups.iter().zip(group_shares.iter()) {
        let members = split_secret(mt, mc, gs)?;
        out.push(
            members
                .into_iter()
                .map(|(mi, value)| Share {
                    identifier: ems.identifier,
                    extendable: ems.extendable,
                    iteration_exponent: ems.iteration_exponent,
                    group_index: *gi,
                    group_threshold,
                    group_count: groups.len() as u8,
                    member_index: mi,
                    member_threshold: mt,
                    value,
                })
                .collect(),
        );
    }
    Ok(out)
}

/// Shares grouped by group index, all with the same common parameters.
pub type Groups = BTreeMap<u8, Vec<Share>>;

/// Group decoded shares; every share must have the same common parameters
/// and, within a group, the same member threshold.
pub fn group_shares(shares: Vec<Share>) -> Result<Groups> {
    let first = shares
        .first()
        .ok_or_else(|| invalid("No shares."))?
        .common();
    let mut groups = Groups::new();
    for s in shares {
        if s.common() != first {
            return Err(invalid(
                "These shares are not from one backup: their first words, group threshold, group count or length differ.",
            ));
        }
        let g = groups.entry(s.group_index).or_default();
        if g.first()
            .is_some_and(|o| o.member_threshold != s.member_threshold)
        {
            return Err(invalid(
                "Shares of one group have different member thresholds.",
            ));
        }
        // Identical shares count once.
        if !g.contains(&s) {
            g.push(s);
        }
    }
    Ok(groups)
}

/// Combine exactly enough shares (python-shamir-mnemonic `recover_ems`):
/// exactly `group_threshold` groups, each with exactly its member threshold.
pub fn recover_ems(groups: &Groups) -> Result<Ems> {
    let first = groups
        .values()
        .next()
        .and_then(|g| g.first())
        .ok_or_else(|| invalid("No shares."))?;
    let c = first.common();
    if groups.len() < c.group_threshold as usize {
        return Err(invalid(format!(
            "Not enough groups: {} of {} needed.",
            groups.len(),
            c.group_threshold
        )));
    }
    if groups.len() != c.group_threshold as usize {
        return Err(invalid(format!(
            "Wrong number of groups: {} given, {} needed.",
            groups.len(),
            c.group_threshold
        )));
    }
    let mut group_values = Vec::new();
    for (&gi, g) in groups {
        let t = g[0].member_threshold;
        if g.len() != t as usize {
            return Err(invalid(format!(
                "Group {}: {} shares given, {t} needed.",
                gi + 1,
                g.len()
            )));
        }
        let raw: Vec<(u8, &[u8])> = g.iter().map(|s| (s.member_index, &s.value[..])).collect();
        group_values.push((gi, recover_secret(t, &raw)?));
    }
    let raw: Vec<(u8, &[u8])> = group_values.iter().map(|(i, v)| (*i, &v[..])).collect();
    let ciphertext = recover_secret(c.group_threshold, &raw)?;
    Ok(Ems {
        identifier: c.identifier,
        extendable: c.extendable,
        iteration_exponent: c.iteration_exponent,
        group_threshold: c.group_threshold,
        group_count: c.group_count,
        ciphertext,
    })
}

/// Parse, group and combine share mnemonics, then decrypt with `passphrase`.
pub fn combine_mnemonics(mnemonics: &[&str], passphrase: &str) -> Result<Zeroizing<Vec<u8>>> {
    let shares = mnemonics
        .iter()
        .map(|m| Share::parse(m))
        .collect::<Result<Vec<_>>>()?;
    recover_ems(&group_shares(shares)?)?.decrypt(passphrase)
}

/// A new single-group backup: `threshold` of `count` shares of a fresh
/// 256-bit master secret, not extendable (ext = 0), iteration exponent 1. Every
/// `threshold`-subset of the shares is recombined (through the words) and
/// decrypted before this returns.
pub struct NewBackup {
    pub master_secret: Zeroizing<Vec<u8>>,
    pub identifier: u16,
    pub shares: Vec<Zeroizing<String>>,
}

pub fn create(threshold: u8, count: u8, passphrase: &str) -> Result<NewBackup> {
    if !(2..=MAX_SHARE_COUNT).contains(&count) || !(2..=count).contains(&threshold) {
        return Err(invalid("Choose between 2 and 16 shares, and a threshold of at least 2 and at most the number of shares."));
    }
    check_passphrase(passphrase)?;
    let ms = random_bytes(32)?;
    let id = random_bytes(2)?;
    let identifier = u16::from_be_bytes([id[0], id[1]]) & ((1 << ID_BITS) - 1);
    let ciphertext = encrypt(
        &ms,
        passphrase,
        NEW_ITERATION_EXPONENT,
        identifier,
        NEW_EXTENDABLE,
    )?;
    let ems = Ems {
        identifier,
        extendable: NEW_EXTENDABLE,
        iteration_exponent: NEW_ITERATION_EXPONENT,
        group_threshold: 1,
        group_count: 1,
        ciphertext,
    };
    let mut groups = split_ems(1, &[(threshold, count)], &ems)?;
    let members = groups
        .pop()
        .ok_or_else(|| BunkerError::internal("Splitting failed."))?;
    let shares: Vec<Zeroizing<String>> = members.iter().map(Share::mnemonic).collect();
    verify_new(&shares, threshold, &ems, &ms, passphrase)?;
    Ok(NewBackup {
        master_secret: ms,
        identifier,
        shares,
    })
}

/// Every `threshold`-subset of `shares`, read back from its words, gives
/// `ems`, and `ems` decrypts to `ms`.
fn verify_new(
    shares: &[Zeroizing<String>],
    threshold: u8,
    ems: &Ems,
    ms: &[u8],
    passphrase: &str,
) -> Result<()> {
    let fail = || BunkerError::internal("The new shares did not recombine; nothing was created.");
    let parsed = shares
        .iter()
        .map(|s| Share::parse(s))
        .collect::<Result<Vec<_>>>()
        .map_err(|_| fail())?;
    let n = parsed.len();
    let k = threshold as usize;
    let mut pick: Vec<usize> = (0..k).collect();
    loop {
        let subset: Vec<Share> = pick.iter().map(|&i| parsed[i].clone()).collect();
        let got = recover_ems(&group_shares(subset)?).map_err(|_| fail())?;
        if !ct_eq(&got.ciphertext, &ems.ciphertext) {
            return Err(fail());
        }
        // Next combination in lexicographic order.
        let Some(pos) = (0..k).rev().find(|&i| pick[i] != i + n - k) else {
            break;
        };
        pick[pos] += 1;
        for j in pos + 1..k {
            pick[j] = pick[j - 1] + 1;
        }
    }
    if !ct_eq(&ems.decrypt(passphrase)?, ms) {
        return Err(fail());
    }
    Ok(())
}

/// Constant-time equality of two byte strings (length is not secret).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_list_shape() {
        let w = words();
        assert_eq!(w.len(), 1024);
        assert_eq!((w[0], w[1023]), ("academic", "zero"));
        assert!(w.windows(2).all(|p| p[0] < p[1]));
        let mut p: Vec<&str> = w.iter().map(|x| &x[..4]).collect();
        p.dedup();
        assert_eq!(p.len(), 1024);
    }

    #[test]
    fn gf_tables_are_a_permutation() {
        let mut seen = [false; 256];
        for &e in EXP.iter() {
            assert!(!seen[e as usize]);
            seen[e as usize] = true;
        }
        assert!(!seen[0]);
    }

    #[test]
    fn create_roundtrips_for_every_preset() {
        for (t, n) in [(2u8, 3u8), (3, 5), (2, 2), (16, 16), (5, 16)] {
            let b = create(t, n, "TREZOR").unwrap();
            assert_eq!(b.shares.len(), n as usize);
            for s in &b.shares {
                assert_eq!(s.split(' ').count(), 33);
            }
            let refs: Vec<&str> = b
                .shares
                .iter()
                .rev()
                .take(t as usize)
                .map(|s| s.as_str())
                .collect();
            assert_eq!(
                &combine_mnemonics(&refs, "TREZOR").unwrap()[..],
                &b.master_secret[..]
            );
            // Too few shares never recover.
            let few: Vec<&str> = b
                .shares
                .iter()
                .take(t as usize - 1)
                .map(|s| s.as_str())
                .collect();
            assert!(combine_mnemonics(&few, "TREZOR").is_err());
            // Another passphrase gives another secret, silently.
            assert_ne!(
                &combine_mnemonics(&refs, "").unwrap()[..],
                &b.master_secret[..]
            );
            let first = Share::parse(&b.shares[0]).unwrap();
            assert!(!first.extendable);
            assert_eq!(first.iteration_exponent, 1);
            assert_eq!(
                (
                    first.group_threshold,
                    first.group_count,
                    first.member_threshold
                ),
                (1, 1, t)
            );
        }
        assert!(create(1, 3, "").is_err());
        assert!(create(4, 3, "").is_err());
        assert!(create(2, 17, "").is_err());
        assert!(create(2, 3, "caf\u{e9}").is_err());
    }

    #[test]
    fn checksum_catches_every_single_word_change() {
        let b = create(2, 3, "").unwrap();
        let idx: Vec<u16> = b.shares[0]
            .split(' ')
            .map(|w| word_index(w).unwrap())
            .collect();
        for pos in 0..idx.len() {
            for delta in [1u16, 7, 512] {
                let mut m = idx.clone();
                m[pos] = (m[pos] + delta) % 1024;
                assert!(Share::from_indices(&m).is_err(), "pos {pos} delta {delta}");
            }
        }
    }
}
