//! SLIP-39 over the FFI: creating a split backup, collecting typed shares
//! for a restore, and "Check my backup".

use std::sync::Mutex;

use zeroize::Zeroizing;

use crate::error::{BunkerError, Result};
use crate::keys;
use crate::slip39::{self, Share};
use crate::wallet::{RecoveredWallet, Slip39Params, WalletSecret};

/// Most distinct backups (identifiers) one restore screen keeps apart.
const MAX_SETS: usize = 4;

fn invalid(m: impl Into<String>) -> BunkerError {
    BunkerError::InvalidMnemonic { message: m.into() }
}

/// The 1024 SLIP-39 words, in order, for the built-in keyboard.
#[uniffi::export]
pub fn slip39_english_words() -> Vec<String> {
    slip39::words().iter().map(|w| w.to_string()).collect()
}

/// A new SLIP-39 wallet and its shares, to be shown once.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Slip39NewWallet {
    /// Each share's words, space-separated, in member order (share 1 first).
    pub shares: Vec<String>,
    /// The wallet to store once the user has written the shares down.
    pub wallet: RecoveredWallet,
}

/// A new wallet backed up as `threshold`-of-`share_count` SLIP-39 shares
/// (one group, 2 <= threshold <= share_count <= 16): a 256-bit master
/// secret from OS randomness, encrypted with `passphrase` (printable ASCII,
/// may be empty), extendable flag off (ext = 0, see
/// [`slip39::NEW_EXTENDABLE`]), iteration exponent 1. Every
/// threshold-subset of the shares is recombined before this returns.
#[uniffi::export]
pub fn slip39_create(
    threshold: u8,
    share_count: u8,
    passphrase: String,
) -> Result<Slip39NewWallet> {
    let passphrase = Zeroizing::new(passphrase);
    let b = slip39::create(threshold, share_count, &passphrase)?;
    let w = WalletSecret::Slip39 {
        master_secret: b.master_secret,
        params: Slip39Params {
            identifier: b.identifier,
            extendable: slip39::NEW_EXTENDABLE,
            iteration_exponent: slip39::NEW_ITERATION_EXPONENT,
            group_threshold: 1,
            group_count: 1,
            member_threshold: threshold,
            member_count: share_count,
        },
    };
    Ok(Slip39NewWallet {
        shares: b.shares.iter().map(|s| s.to_string()).collect(),
        wallet: RecoveredWallet::of(&w)?,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Slip39GroupProgress {
    /// 0-based group index.
    pub group_index: u8,
    pub member_threshold: u8,
    pub entered: u8,
}

/// Shares entered so far for one backup (one identifier).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Slip39SetProgress {
    pub identifier: u16,
    /// The first two words, shared by every share of this backup.
    pub prefix: String,
    pub group_threshold: u8,
    pub group_count: u8,
    pub groups: Vec<Slip39GroupProgress>,
    pub complete: bool,
    /// e.g. "1 of 2 shares entered" or "1 of 2 groups complete".
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Slip39Progress {
    pub sets: Vec<Slip39SetProgress>,
    /// Some backup has enough shares: ask for the passphrase and recover.
    pub complete: bool,
    pub shares_entered: u32,
}

/// Result of "Check my backup" for a SLIP-39 wallet.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Slip39BackupCheck {
    pub matches: bool,
    pub message: String,
}

fn set_progress(shares: &[Share]) -> Slip39SetProgress {
    let c = shares[0].common();
    let mut groups: Vec<Slip39GroupProgress> = Vec::new();
    for s in shares {
        match groups.iter_mut().find(|g| g.group_index == s.group_index) {
            Some(g) => g.entered += 1,
            None => groups.push(Slip39GroupProgress {
                group_index: s.group_index,
                member_threshold: s.member_threshold,
                entered: 1,
            }),
        }
    }
    groups.sort_by_key(|g| g.group_index);
    let done = groups
        .iter()
        .filter(|g| g.entered >= g.member_threshold)
        .count();
    let complete = done >= c.group_threshold as usize;
    let summary = if c.group_count == 1 {
        let g = &groups[0];
        format!("{} of {} shares entered", g.entered, g.member_threshold)
    } else {
        let detail: Vec<String> = groups
            .iter()
            .map(|g| {
                format!(
                    "group {}: {} of {}",
                    g.group_index + 1,
                    g.entered,
                    g.member_threshold
                )
            })
            .collect();
        format!(
            "{done} of {} groups complete ({})",
            c.group_threshold,
            detail.join(", ")
        )
    };
    Slip39SetProgress {
        identifier: c.identifier,
        prefix: shares[0].prefix(),
        group_threshold: c.group_threshold,
        group_count: c.group_count,
        groups,
        complete,
        summary,
    }
}

/// Exactly the shares to combine from a complete set: the first
/// `group_threshold` complete groups.
fn minimal(shares: &[Share]) -> Option<slip39::Groups> {
    let p = set_progress(shares);
    if !p.complete {
        return None;
    }
    let mut out = slip39::Groups::new();
    for g in p
        .groups
        .iter()
        .filter(|g| g.entered >= g.member_threshold)
        .take(p.group_threshold as usize)
    {
        out.insert(
            g.group_index,
            shares
                .iter()
                .filter(|s| s.group_index == g.group_index)
                .cloned()
                .collect(),
        );
    }
    Some(out)
}

/// Collects typed SLIP-39 shares, grouped by backup (identifier), checks
/// each one as it is added, and combines them. The shares stay in this
/// object (wiped on drop or [`Slip39Restore::reset`]).
#[derive(uniffi::Object, Default)]
pub struct Slip39Restore {
    sets: Mutex<Vec<Vec<Share>>>,
}

impl Slip39Restore {
    fn sets(&self) -> std::sync::MutexGuard<'_, Vec<Vec<Share>>> {
        self.sets.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn progress_of(sets: &[Vec<Share>]) -> Slip39Progress {
        let sets: Vec<Slip39SetProgress> = sets.iter().map(|s| set_progress(s)).collect();
        Slip39Progress {
            complete: sets.iter().any(|s| s.complete),
            shares_entered: sets
                .iter()
                .map(|s| s.groups.iter().map(|g| u32::from(g.entered)).sum::<u32>())
                .sum(),
            sets,
        }
    }

    fn complete_ems(&self) -> Result<slip39::Ems> {
        let sets = self.sets();
        let groups = sets
            .iter()
            .find_map(|s| minimal(s))
            .ok_or_else(|| invalid("Not enough shares yet."))?;
        slip39::recover_ems(&groups)
    }
}

#[uniffi::export]
impl Slip39Restore {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }

    /// Check one typed share (word list, RS1024 checksum, structure) and add
    /// it. Refused: a share entered twice, a second share with the same
    /// number, more shares than a group needs, a share whose first words
    /// match a backup already entered but whose settings differ.
    pub fn add_share(&self, words: String) -> Result<Slip39Progress> {
        let words = Zeroizing::new(words);
        let share = Share::parse(&words)?;
        if !keys::SEED_LENGTHS.contains(&share.value.len()) {
            return Err(invalid("Bunker restores SLIP-39 backups of 128, 256 or 512 bits (shares of 20, 33 or 59 words)."));
        }
        let mut sets = self.sets();
        match sets
            .iter_mut()
            .find(|s| s[0].identifier == share.identifier)
        {
            Some(set) => {
                if set[0].common() != share.common() {
                    return Err(invalid(
                        "This share starts like the ones already entered but its settings differ (group threshold, group \
                         count, length or flags). It is from another backup or was typed wrongly.",
                    ));
                }
                if set.iter().any(|s| s == &share) {
                    return Err(invalid("You already entered this share."));
                }
                let group: Vec<&Share> = set
                    .iter()
                    .filter(|s| s.group_index == share.group_index)
                    .collect();
                if group
                    .iter()
                    .any(|s| s.member_threshold != share.member_threshold)
                {
                    return Err(invalid("This share's group needs a different number of shares than the others of its group; it was typed wrongly or is from another backup."));
                }
                if group.iter().any(|s| s.member_index == share.member_index) {
                    return Err(invalid("A different share with the same number was already entered. One of them is wrong."));
                }
                if group.len() >= share.member_threshold as usize {
                    return Err(invalid("You already entered enough shares of this group."));
                }
                if set_progress(set).complete {
                    return Err(invalid(
                        "You already entered enough shares. Continue with the passphrase.",
                    ));
                }
                set.push(share);
            }
            None => {
                if sets.len() >= MAX_SETS {
                    return Err(invalid("Too many different backups entered. Start again."));
                }
                sets.push(vec![share]);
            }
        }
        Ok(Self::progress_of(&sets))
    }

    pub fn progress(&self) -> Slip39Progress {
        Self::progress_of(&self.sets())
    }

    /// Forget every share entered.
    pub fn reset(&self) {
        self.sets().clear();
    }

    /// Combine the complete backup and decrypt it with `passphrase` (empty
    /// allowed). Any passphrase gives a wallet: the user confirms it by its
    /// first address.
    pub fn recover(&self, passphrase: String) -> Result<RecoveredWallet> {
        let passphrase = Zeroizing::new(passphrase);
        let ems = self.complete_ems()?;
        let ms = ems.decrypt(&passphrase)?;
        let single = ems.group_count == 1;
        let threshold = if single { self.complete_threshold() } else { 0 };
        let w = WalletSecret::Slip39 {
            master_secret: ms,
            params: Slip39Params {
                identifier: ems.identifier,
                extendable: ems.extendable,
                iteration_exponent: ems.iteration_exponent,
                group_threshold: ems.group_threshold,
                group_count: ems.group_count,
                member_threshold: threshold,
                member_count: 0,
            },
        };
        RecoveredWallet::of(&w)
    }

    /// "Check my backup": combine the shares entered, decrypt with
    /// `passphrase`, and compare with the stored SLIP-39 wallet `secret`
    /// (identifier and master secret, constant time).
    pub fn check_wallet(&self, secret: Vec<u8>, passphrase: String) -> Result<Slip39BackupCheck> {
        let secret = Zeroizing::new(secret);
        let passphrase = Zeroizing::new(passphrase);
        let WalletSecret::Slip39 {
            master_secret,
            params,
        } = WalletSecret::decode(&secret)?
        else {
            return Err(BunkerError::NotSupported {
                message: "This wallet is not a SLIP-39 wallet.".into(),
            });
        };
        let ems = self.complete_ems()?;
        let ms = ems.decrypt(&passphrase)?;
        let same_secret = slip39::ct_eq(&ms, &master_secret);
        let same_id = ems.identifier == params.identifier;
        let (matches, message) = match (same_secret, same_id) {
            (true, true) => (true, "Your shares and passphrase restore this wallet.".to_string()),
            (true, false) => (
                true,
                "These shares and passphrase restore this wallet, but they are from another share set of it (different first words)."
                    .to_string(),
            ),
            (false, true) => (
                false,
                "The shares belong together, but with this passphrase they give a different wallet. Check the passphrase."
                    .to_string(),
            ),
            (false, false) => (false, "These shares are from a different backup; they do not restore this wallet.".to_string()),
        };
        Ok(Slip39BackupCheck { matches, message })
    }
}

impl Slip39Restore {
    /// Member threshold of the complete single-group set.
    fn complete_threshold(&self) -> u8 {
        let sets = self.sets();
        sets.iter()
            .find(|s| set_progress(s).complete)
            .map(|s| s[0].member_threshold)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallet::{wallet_info, WalletKind};

    #[test]
    fn create_restore_and_check() {
        let created = slip39_create(2, 3, "pass".into()).unwrap();
        assert_eq!(created.shares.len(), 3);
        assert_eq!(created.wallet.info.backup, "SLIP-39 shares: any 2 of 3");
        assert_eq!(created.wallet.info.kind, WalletKind::Slip39);

        let r = Slip39Restore::new();
        let p = r.add_share(created.shares[2].to_uppercase()).unwrap();
        assert!(!p.complete);
        assert_eq!(p.sets[0].summary, "1 of 2 shares entered");
        assert!(r.add_share(created.shares[2].clone()).is_err(), "duplicate");
        assert!(r.recover("pass".into()).is_err(), "not enough");
        let p = r.add_share(format!("  {}  ", created.shares[0])).unwrap();
        assert!(p.complete);
        assert!(
            r.add_share(created.shares[1].clone()).is_err(),
            "already enough"
        );

        let back = r.recover("pass".into()).unwrap();
        assert_eq!(back.first_address, created.wallet.first_address);
        assert_eq!(back.fingerprint, created.wallet.fingerprint);
        let info = wallet_info(back.secret.clone()).unwrap();
        assert_eq!(info.backup, "SLIP-39 shares: 2 needed");
        // Restored and created secrets differ only in the unknown share count.
        assert_eq!(back.secret[..9], created.wallet.secret[..9]);
        assert_eq!(back.secret[10..], created.wallet.secret[10..]);

        assert!(
            r.check_wallet(created.wallet.secret.clone(), "pass".into())
                .unwrap()
                .matches
        );
        let wrong = r
            .check_wallet(created.wallet.secret.clone(), "Pass".into())
            .unwrap();
        assert!(!wrong.matches);
        assert!(wrong.message.contains("passphrase"), "{}", wrong.message);
        let other = slip39_create(2, 3, "pass".into()).unwrap();
        assert!(
            !r.check_wallet(other.wallet.secret, "pass".into())
                .unwrap()
                .matches
        );
        let bip39 = crate::wallet::bip39_wallet_secret(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about".into(),
        )
        .unwrap();
        assert!(r.check_wallet(bip39, "pass".into()).is_err());

        r.reset();
        assert_eq!(r.progress().shares_entered, 0);
    }

    #[test]
    fn shares_of_two_backups_stay_apart() {
        let a = slip39_create(2, 3, String::new()).unwrap();
        let b = slip39_create(3, 5, String::new()).unwrap();
        let r = Slip39Restore::new();
        r.add_share(a.shares[0].clone()).unwrap();
        r.add_share(b.shares[0].clone()).unwrap();
        let p = r.add_share(b.shares[4].clone()).unwrap();
        assert_eq!(p.sets.len(), 2);
        assert!(!p.complete);
        assert_eq!(p.sets[1].summary, "2 of 3 shares entered");
        let p = r.add_share(a.shares[1].clone()).unwrap();
        assert!(p.complete && p.sets[0].complete && !p.sets[1].complete);
        assert_eq!(
            r.recover(String::new()).unwrap().first_address,
            a.wallet.first_address
        );
    }

    #[test]
    fn typos_are_refused_as_entered() {
        let a = slip39_create(2, 3, String::new()).unwrap();
        let r = Slip39Restore::new();
        let mut words: Vec<&str> = a.shares[0].split(' ').collect();
        words.swap(10, 11);
        if words[10] != words[11] {
            assert!(r.add_share(words.join(" ")).is_err());
        }
        assert!(r.add_share(a.shares[0].replacen(' ', "  x ", 1)).is_err());
        assert!(r
            .add_share(
                a.shares[0]
                    .split(' ')
                    .take(32)
                    .collect::<Vec<_>>()
                    .join(" ")
            )
            .is_err());
        assert_eq!(r.progress().shares_entered, 0);
    }
}
