//! The browser's view of the companion (wasm-bindgen). Numbers too wide for
//! JavaScript cross as decimal strings, bytes as Uint8Array, addresses as
//! EIP-55 text.

use wasm_bindgen::prelude::*;

use crate::{
    checksum_address, qr, ur, Account, Error, SignRequest, Tx, UR_HDKEY, UR_SIGNATURE,
    UR_SIGN_REQUEST,
};

fn js(e: Error) -> JsError {
    JsError::new(&e.to_string())
}

fn address(text: &str) -> Result<[u8; 20], JsError> {
    let h = text.strip_prefix("0x").unwrap_or(text);
    let ok = h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit());
    if !ok {
        return Err(JsError::new("not an address"));
    }
    let mut out = [0u8; 20];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&h[2 * i..2 * i + 2], 16)
            .map_err(|_| JsError::new("not an address"))?;
    }
    Ok(out)
}

/// A paired Bunker wallet.
#[wasm_bindgen]
pub struct Pairing(Account);

#[wasm_bindgen]
impl Pairing {
    /// From the bytes a pairing scan returned, or ones stored earlier.
    #[wasm_bindgen(constructor)]
    pub fn new(hdkey: &[u8]) -> Result<Pairing, JsError> {
        Account::from_hdkey(hdkey).map(Pairing).map_err(js)
    }
    /// Address number `index` of the wallet (m/44'/60'/0'/0/index).
    pub fn address(&self, index: u32) -> Result<String, JsError> {
        self.0
            .address(index)
            .map(|a| checksum_address(&a))
            .map_err(js)
    }
    /// The address index this pairing is limited to, or undefined when the
    /// pairing covers the whole key set.
    pub fn only_index(&self) -> Option<u32> {
        self.0.only_index()
    }
    /// The wallet's master fingerprint, 8 hex digits, as Bunker shows it.
    pub fn fingerprint(&self) -> String {
        format!("{:08x}", self.0.master_fingerprint)
    }
    pub fn name(&self) -> String {
        self.0.name.clone()
    }
    /// The bytes to store so the pairing survives a reload.
    pub fn hdkey(&self) -> Vec<u8> {
        self.0.hdkey().to_vec()
    }
    /// Build the request for one transaction. `id` is 16 random bytes.
    /// `gas_price` and `value` are decimal wei.
    #[allow(clippy::too_many_arguments)]
    pub fn request(
        &self,
        index: u32,
        chain_id: u32,
        nonce: f64,
        gas_price: &str,
        gas_limit: f64,
        to: &str,
        value: &str,
        data: &[u8],
        id: &[u8],
        origin: &str,
        fragment: u32,
    ) -> Result<Request, JsError> {
        let whole = |n: f64, what: &str| {
            if n >= 0.0 && n.fract() == 0.0 && n <= 9_007_199_254_740_991.0 {
                Ok(n as u64)
            } else {
                Err(JsError::new(what))
            }
        };
        let tx = Tx {
            chain_id: chain_id as u64,
            nonce: whole(nonce, "nonce is not a whole number")?,
            gas_price: gas_price
                .parse()
                .map_err(|_| JsError::new("gas price is not a decimal number of wei"))?,
            gas_limit: whole(gas_limit, "gas limit is not a whole number")?,
            to: address(to)?,
            value: value
                .parse()
                .map_err(|_| JsError::new("value is not a decimal number of wei"))?,
            data: data.to_vec(),
        };
        let id: [u8; 16] = id
            .try_into()
            .map_err(|_| JsError::new("the request id must be 16 bytes"))?;
        let req = SignRequest::new(&self.0, index, tx, id, origin).map_err(js)?;
        let enc = ur::Encoder::new(&req.cbor, UR_SIGN_REQUEST, fragment as usize).map_err(js)?;
        Ok(Request { req, enc })
    }
}

/// One request to the phone: the QR strings to show, and the check of its answer.
#[wasm_bindgen]
pub struct Request {
    req: SignRequest,
    enc: ur::Encoder,
}

#[wasm_bindgen]
impl Request {
    /// 1: one still QR code. More: show `next_part` in a loop.
    pub fn part_count(&self) -> u32 {
        self.enc.part_count() as u32
    }
    pub fn next_part(&mut self) -> Result<String, JsError> {
        self.enc.next_part().map_err(js)
    }
    pub fn from(&self) -> String {
        checksum_address(&self.req.from)
    }
    /// Check the scanned `eth-signature` bytes and return the signed
    /// transaction as 0x hex, ready for eth_sendRawTransaction. Throws unless
    /// the signature is the paired address's signature of this very request.
    pub fn finish(&self, signature: &[u8]) -> Result<String, JsError> {
        let signed = self.req.finish(signature).map_err(js)?;
        Ok(format!(
            "0x{}",
            signed
                .raw
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        ))
    }
}

/// Collects one message from camera frames.
#[wasm_bindgen]
pub struct Scanner(ur::Decoder);

#[wasm_bindgen]
impl Scanner {
    /// `kind`: "pairing" for the phone's account code, "signature" for its answer.
    #[wasm_bindgen(constructor)]
    pub fn new(kind: &str) -> Result<Scanner, JsError> {
        match kind {
            "pairing" => Ok(Scanner(ur::Decoder::new(UR_HDKEY))),
            "signature" => Ok(Scanner(ur::Decoder::new(UR_SIGNATURE))),
            _ => Err(JsError::new("scanner kind must be pairing or signature")),
        }
    }
    /// Look for a QR code in one RGBA frame. Returns how many distinct codes
    /// have been read so far, or -1 when the frame showed none. Throws when
    /// the frame shows a QR code that is not the one wanted.
    pub fn frame(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<i32, JsError> {
        match qr::decode_rgba(rgba, width as usize, height as usize) {
            None => Ok(-1),
            Some(text) => self.text(&text),
        }
    }
    /// The same for a QR code's text, when something else did the reading.
    pub fn text(&mut self, text: &str) -> Result<i32, JsError> {
        self.0.receive(text).map(|p| p.received as i32).map_err(js)
    }
    /// The whole message once every part is in.
    pub fn message(&self) -> Option<Vec<u8>> {
        self.0.message().map(<[u8]>::to_vec)
    }
}

/// The modules of a QR code for `text`, row by row, 1 = dark; the side is the
/// square root of the length. Draw it with four modules of light margin.
#[wasm_bindgen]
pub fn qr_modules(text: &str) -> Result<Vec<u8>, JsError> {
    qr::encode(text).map(|c| c.modules).map_err(js)
}
