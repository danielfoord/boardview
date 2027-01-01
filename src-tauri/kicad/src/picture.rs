//! The pixels of pictures, turned and mirrored as KiCad does it. They can be PNG, JPEG and GIF, and are PNG afterwards.

use crate::place::atoms;
use crate::sexpr::List;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::imageops::{rotate90, rotate180, rotate270};
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::io::Cursor;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Look {
    /// By so many quarters, against the clock.
    Turn(i64),
    /// Left becomes right.
    Mirror,
    /// Top becomes bottom.
    Over,
}

fn bytes(data: &List) -> Option<Vec<u8>> {
    STANDARD.decode(atoms(data).flat_map(|a| a.value().into_owned().into_bytes()).collect::<Vec<u8>>()).ok().filter(|b| !b.is_empty())
}

/// The new `(data …)`, or nothing if there is no picture in it.
pub(crate) fn seen(data: &List, look: Look) -> Result<Option<String>, String> {
    if atoms(data).next().is_none() || matches!(look, Look::Turn(n) if n.rem_euclid(4) == 0) {
        return Ok(None);
    }
    let broken = || "A picture can't be read, so it can't be turned or mirrored.".to_string();
    let old = bytes(data).ok_or_else(broken)?;
    let picture = image::load_from_memory(&old).map_err(|_| broken())?;
    let new = match look {
        Look::Turn(n) => match n.rem_euclid(4) {
            1 => picture.rotate270(),
            2 => picture.rotate180(),
            _ => picture.rotate90(),
        },
        Look::Mirror => picture.fliph(),
        Look::Over => picture.flipv(),
    };
    let mut png = Cursor::new(vec![]);
    // KiCad keeps eight bits of each colour too.
    let new = if new.color().bits_per_pixel() / u16::from(new.color().channel_count()) > 8 { DynamicImage::from(new.to_rgba8()) } else { new };
    new.write_to(&mut png, ImageFormat::Png).map_err(|_| broken())?;
    let mut png = png.into_inner();
    if let Some([across, down]) = density(&old) {
        let sideways = matches!(look, Look::Turn(n) if n.rem_euclid(2) == 1);
        // Behind the first chunk, which is always as long.
        png.splice(33..33, resolution(if sideways { [down, across] } else { [across, down] }));
    }
    // KiCad has 76 letters on a line.
    let text = STANDARD.encode(png);
    let lines: Vec<String> = text.as_bytes().chunks(76).map(|c| format!("\"{}\"", String::from_utf8_lossy(c))).collect();
    Ok(Some(format!("(data {})", lines.join(" "))))
}

/// Whether two are the same to look at, however they are packed. One in a footprint is turned with it by quarters only, so which
/// way up it is says nothing once that was at another angle.
pub(crate) fn same(a: &List, b: &List) -> bool {
    let (Some(a), Some(b)) = (bytes(a), bytes(b)) else { return false };
    if a == b {
        return true;
    }
    // Everyone unpacks a JPEG a little differently.
    let most = if [&a, &b].iter().any(|p| p.starts_with(&[0xff, 0xd8])) { 6 } else { 0 };
    let seen = |p: &[u8]| image::load_from_memory(p).ok().map(|p| p.to_rgba8());
    let Some((a, b)) = seen(&a).zip(seen(&b)) else { return false };
    let near = |b: &RgbaImage| {
        let off = || a.iter().zip(b.iter()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>();
        a.dimensions() == b.dimensions() && off() <= most * a.len() as u64
    };
    near(&b) || near(&rotate90(&b)) || near(&rotate180(&b)) || near(&rotate270(&b))
}

/// How many pixels it has for each metre, which says how large it is. KiCad counts whole ones for each centimetre.
fn density(file: &[u8]) -> Option<[u32; 2]> {
    let number = |at: usize, n: usize| file.get(at..at + n).map(|b| b.iter().fold(0u32, |v, b| v << 8 | u32::from(*b)));
    if file.starts_with(b"\x89PNG") {
        // Its parts: their length, name, contents and a checksum.
        let mut at = 8;
        loop {
            match file.get(at + 4..at + 8)? {
                b"pHYs" if file.get(at + 16) == Some(&1) => return Some([number(at + 8, 4)?, number(at + 12, 4)?]),
                b"pHYs" | b"IDAT" => return None,
                _ => at += number(at, 4)? as usize + 12,
            }
        }
    }
    if file.starts_with(&[0xff, 0xd8]) {
        let mut at = 2;
        while file.get(at) == Some(&0xff) {
            if file[at + 1..].starts_with(&[0xe0]) && file.get(at + 4..at + 8) == Some(b"JFIF") {
                let of = |v: u32| if file[at + 11] == 2 { v * 100 } else { (f64::from(v) / 2.54).round() as u32 * 100 };
                let [x, y] = [number(at + 12, 2)?, number(at + 14, 2)?];
                return (x > 1 && y > 1).then(|| [of(x), of(y)]);
            }
            at += 2 + number(at + 2, 2)? as usize;
        }
    }
    None
}

/// That as a part of a PNG.
fn resolution([x, y]: [u32; 2]) -> Vec<u8> {
    let mut part = b"pHYs".to_vec();
    part.extend([x.to_be_bytes(), y.to_be_bytes()].concat());
    part.push(1);
    let sum = part.iter().fold(!0u32, |sum, b| (0..8).fold(sum ^ u32::from(*b), |s, _| if s & 1 == 1 { s >> 1 ^ 0xedb8_8320 } else { s >> 1 }));
    [&9u32.to_be_bytes()[..], &part, &(!sum).to_be_bytes()].concat()
}
