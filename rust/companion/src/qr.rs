//! QR codes: the modules to draw, and reading one out of a camera frame.

use crate::Error;

/// A QR code as a square of modules, row by row, 1 = dark. No quiet zone:
/// leave four modules of light margin around it when drawing.
pub struct Code {
    pub size: usize,
    pub modules: Vec<u8>,
}

pub fn encode(text: &str) -> Result<Code, Error> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Low)
        .map_err(|_| Error::Invalid("too much data for one QR code"))?;
    let size = qr.size() as usize;
    let mut modules = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            modules.push(qr.get_module(x as i32, y as i32) as u8);
        }
    }
    Ok(Code { size, modules })
}

/// Read the first QR code in a greyscale image (one byte per pixel, row by
/// row). `None` when there is none, which is the usual case for a camera
/// frame.
pub fn decode_luma(luma: &[u8], width: usize, height: usize) -> Option<String> {
    if width == 0 || height == 0 || luma.len() != width * height {
        return None;
    }
    let mut img =
        rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| luma[y * width + x]);
    img.detect_grids()
        .into_iter()
        .find_map(|g| g.decode().ok().map(|(_, text)| text))
}

/// [`decode_luma`] for RGBA pixels, the form a canvas gives.
pub fn decode_rgba(rgba: &[u8], width: usize, height: usize) -> Option<String> {
    if rgba.len() != width * height * 4 {
        return None;
    }
    let luma: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8)
        .collect();
    decode_luma(&luma, width, height)
}
