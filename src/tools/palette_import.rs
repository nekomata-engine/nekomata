//! Palette files from other programs, read for the palette editor's
//! import (ADR 0035): a dropped file's colors, in order, by its
//! extension. [`super::palette_doc::PaletteDoc::import`] puts them in the
//! palette by position; the tests are there.

use super::palette_doc::parse_hex;

/// The extensions [`read`] knows, as the refusal lists them.
const KNOWN: &str = ".hex, .gpl, .pal, .txt or .png";

/// The colors of a palette file of extension `ext` (any case, no dot),
/// slot 1 first; the refusal when it isn't one or doesn't read.
pub(super) fn read(bytes: &[u8], ext: &str) -> Result<Vec<(u8, u8, u8)>, String> {
    let ext = ext.to_ascii_lowercase();
    if ext == "png" {
        return png(bytes);
    }
    if !["hex", "gpl", "pal", "txt"].contains(&ext.as_str()) {
        return Err(format!("can't import a .{ext} file: use {KNOWN}"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "the file isn't text".to_owned())?;
    match ext.as_str() {
        "hex" => hex(text),
        "gpl" => gpl(text),
        "pal" => jasc(text),
        _ => paint_net(text),
    }
}

/// The file's lines with their 1-based numbers, trimmed, blank ones left
/// out.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty())
}

/// One `rrggbb` per line.
fn hex(text: &str) -> Result<Vec<(u8, u8, u8)>, String> {
    lines(text)
        .map(|(n, line)| parse_hex(line).ok_or_else(|| format!("line {n} isn't a rrggbb color")))
        .collect()
}

/// Three decimal channels `r g b` at the start of `line`, anything after
/// them (a GIMP color name) ignored.
fn decimal(n: usize, line: &str) -> Result<(u8, u8, u8), String> {
    let bad = || format!("line {n} isn't a red green blue color");
    let mut channels = line.split_whitespace().map(|v| v.parse::<u8>());
    let mut next = || channels.next().and_then(Result::ok).ok_or_else(bad);
    Ok((next()?, next()?, next()?))
}

/// GIMP's `.gpl`: a `GIMP Palette` line, header lines (`Name:`,
/// `Columns:`) and `#` comments, then `r g b name` per line.
fn gpl(text: &str) -> Result<Vec<(u8, u8, u8)>, String> {
    let mut lines = lines(text);
    if lines.next().map(|(_, l)| l) != Some("GIMP Palette") {
        return Err("a .gpl file starts with \"GIMP Palette\"".into());
    }
    lines
        .filter(|(_, l)| {
            !l.starts_with('#') && !l.starts_with("Name:") && !l.starts_with("Columns:")
        })
        .map(|(n, line)| decimal(n, line))
        .collect()
}

/// JASC's `.pal`: `JASC-PAL`, a version, the color count, then `r g b`
/// per line.
fn jasc(text: &str) -> Result<Vec<(u8, u8, u8)>, String> {
    let mut lines = lines(text);
    if lines.next().map(|(_, l)| l) != Some("JASC-PAL") {
        return Err("a .pal file starts with \"JASC-PAL\"".into());
    }
    let _version = lines.next();
    let count: usize = lines
        .next()
        .and_then(|(_, l)| l.parse().ok())
        .ok_or("a .pal file gives its color count on line 3")?;
    let colors = lines
        .map(|(n, line)| decimal(n, line))
        .collect::<Result<Vec<_>, _>>()?;
    if colors.len() != count {
        return Err(format!(
            "the .pal file says {count} colors but lists {}",
            colors.len()
        ));
    }
    Ok(colors)
}

/// Paint.NET's `.txt`: `;` comments, then one `aarrggbb` per line (the
/// alpha ignored).
fn paint_net(text: &str) -> Result<Vec<(u8, u8, u8)>, String> {
    lines(text)
        .filter(|(_, l)| !l.starts_with(';'))
        .map(|(n, line)| {
            let rgb = line.get(2..).filter(|_| line.len() == 8);
            rgb.and_then(parse_hex)
                .ok_or_else(|| format!("line {n} isn't an aarrggbb color"))
        })
        .collect()
}

/// A PNG's distinct opaque colors, in reading order.
fn png(bytes: &[u8]) -> Result<Vec<(u8, u8, u8)>, String> {
    let bad = |e: png::DecodingError| format!("the PNG doesn't read: {e}");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(bad)?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).map_err(bad)?;
    let pixels = &buf[..frame.buffer_size()];
    let rgba = |p: &[u8]| match frame.color_type {
        png::ColorType::Rgba => (p[0], p[1], p[2], p[3]),
        png::ColorType::Rgb => (p[0], p[1], p[2], 255),
        png::ColorType::GrayscaleAlpha => (p[0], p[0], p[0], p[1]),
        _ => (p[0], p[0], p[0], 255),
    };
    let mut colors = Vec::new();
    for p in pixels.chunks_exact(frame.color_type.samples()) {
        let (r, g, b, a) = rgba(p);
        if a == 255 && !colors.contains(&(r, g, b)) {
            colors.push((r, g, b));
        }
    }
    Ok(colors)
}
