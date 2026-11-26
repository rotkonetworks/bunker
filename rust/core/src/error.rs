//! The one error type that crosses the FFI. Every variant carries a message
//! written for the person holding the phone, so the app can show it as is.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
#[uniffi(flat_error)]
pub enum BunkerError {
    /// The recovery phrase is not a valid English BIP39 phrase.
    InvalidMnemonic { message: String },
    /// The QR code could not be read as a UR, or is not the kind expected.
    InvalidQr { message: String },
    /// The request is well formed but asks for something Bunker does not do yet
    /// (typed data, personal messages).
    NotSupported { message: String },
    /// The request or transaction is for another chain.
    WrongChain { message: String },
    /// A valid BNB Smart Chain Testnet (chain 97) request while Testnet is
    /// off in Settings. The app offers to turn Testnet on and review again.
    TestnetRequest { message: String },
    /// A valid BNB Smart Chain (chain 56) request while Testnet is on in
    /// Settings. The app offers to turn Testnet off and review again.
    MainnetRequest { message: String },
    /// The request is for another wallet, another account or another path.
    WrongAccount { message: String },
    /// The transaction is valid but Bunker cannot show what it does, so it
    /// will not sign it.
    CannotDisplay { message: String },
    /// A valid transaction whose calldata no handler or descriptor
    /// recognises. Refused like [`BunkerError::CannotDisplay`] unless the
    /// caller passes `allow_blind = true`, in which case it is reviewed as a
    /// [`crate::ReviewKind::BlindTransaction`]. Nothing else is ever
    /// eligible: a call a handler recognises and refuses stays
    /// `CannotDisplay` (or `Malformed`).
    NeedsBlindSigning { message: String },
    /// The request or transaction bytes are malformed.
    Malformed { message: String },
    /// Unexpected failure inside the core (randomness, key derivation).
    Internal { message: String },
    /// A token list that fails its signature or format checks, or a build
    /// without a token list key.
    InvalidTokenList { message: String },
}

impl BunkerError {
    pub(crate) fn qr(m: impl Into<String>) -> Self {
        Self::InvalidQr { message: m.into() }
    }
    pub(crate) fn malformed(m: impl Into<String>) -> Self {
        Self::Malformed { message: m.into() }
    }
    pub(crate) fn cannot_display(m: impl Into<String>) -> Self {
        Self::CannotDisplay { message: m.into() }
    }
    pub(crate) fn wrong_account(m: impl Into<String>) -> Self {
        Self::WrongAccount { message: m.into() }
    }
    pub(crate) fn wrong_chain(m: impl Into<String>) -> Self {
        Self::WrongChain { message: m.into() }
    }
    pub(crate) fn internal(m: impl Into<String>) -> Self {
        Self::Internal { message: m.into() }
    }
    pub(crate) fn token_list(m: impl Into<String>) -> Self {
        Self::InvalidTokenList { message: m.into() }
    }

    /// The user-facing message.
    pub fn message(&self) -> &str {
        match self {
            Self::InvalidMnemonic { message }
            | Self::InvalidQr { message }
            | Self::NotSupported { message }
            | Self::WrongChain { message }
            | Self::TestnetRequest { message }
            | Self::MainnetRequest { message }
            | Self::WrongAccount { message }
            | Self::CannotDisplay { message }
            | Self::NeedsBlindSigning { message }
            | Self::Malformed { message }
            | Self::Internal { message }
            | Self::InvalidTokenList { message } => message,
        }
    }
}

impl fmt::Display for BunkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for BunkerError {}

pub type Result<T> = std::result::Result<T, BunkerError>;
