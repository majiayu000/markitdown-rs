//! Content sniffing standing in for magika: a label with the MIME type and
//! extensions magika reports for it. Only the labels the converters can act
//! on are produced; anything else is "unknown", like magika's fallback.

use crate::zip::Archive;

#[derive(Debug, Clone, PartialEq)]
pub struct Sniff {
    pub mimetype: &'static str,
    pub extensions: &'static [&'static str],
    pub is_text: bool,
}

const fn sniff(
    mimetype: &'static str,
    extensions: &'static [&'static str],
    is_text: bool,
) -> Sniff {
    Sniff {
        mimetype,
        extensions,
        is_text,
    }
}

pub fn identify(data: &[u8], infer_word_main_part: bool) -> Option<Sniff> {
    if data.is_empty() {
        return None;
    }
    // magika does not run its model on fewer than 8 bytes (after stripping
    // leading whitespace from the first 4096): UTF-8 is text, else unknown
    let block = &data[..data.len().min(4096)];
    let start = block
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        .unwrap_or(block.len());
    if data.len() < 8 || block.len() - start < 8 {
        let few = if data.len() < 8 { data } else { block };
        return std::str::from_utf8(few)
            .is_ok()
            .then(|| sniff("text/plain", &["txt"], true));
    }
    // readers accept the header anywhere in the first 1024 bytes, and so
    // does magika's model
    if data[..data.len().min(1024)]
        .windows(5)
        .any(|w| w == b"%PDF-")
    {
        return Some(sniff("application/pdf", &["pdf"], false));
    }
    if data.starts_with(b"PK\x03\x04") {
        // an unreadable "zip" that is really text is text to magika
        if Archive::new(data).is_err()
            && let Some(text) = identify_text(data)
        {
            return Some(text);
        }
        return Some(identify_zip(data, infer_word_main_part));
    }
    if data.starts_with(b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1") {
        return identify_ole(data);
    }
    if data.starts_with(b"\xFF\xD8\xFF") {
        return Some(sniff("image/jpeg", &["jpg", "jpeg"], false));
    }
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(sniff("image/png", &["png"], false));
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return Some(sniff("image/gif", &["gif"], false));
    }
    if data.len() > 12 && data.starts_with(b"RIFF") && &data[8..12] == b"WAVE" {
        return Some(sniff("audio/x-wav", &["wav"], false));
    }
    // a UTF-16LE byte order mark also looks like an MPEG frame sync
    if data.starts_with(b"\xFF\xFE")
        && let Some(text) = identify_text(data)
    {
        return Some(text);
    }
    if data.starts_with(b"ID3") || (data.len() > 1 && data[0] == 0xFF && data[1] & 0xE0 == 0xE0) {
        return Some(sniff("audio/mpeg", &["mp3"], false));
    }
    if data.len() > 12 && &data[4..8] == b"ftyp" {
        return Some(sniff(
            "video/mp4",
            &["mov", "mp4", "m4a", "m4v", "3gp"],
            false,
        ));
    }
    identify_text(data)
}

fn identify_zip(data: &[u8], infer_word_main_part: bool) -> Sniff {
    let Ok(mut z) = Archive::new(data) else {
        return sniff("application/zip", &["zip"], false);
    };
    if z.contains("word/document.xml") {
        return sniff(
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            &["docx", "docm"],
            false,
        );
    }
    if z.contains("ppt/presentation.xml") {
        return sniff(
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            &["pptx", "pptm"],
            false,
        );
    }
    if z.contains("xl/workbook.xml") {
        return sniff(
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            &["xlsx", "xlsm"],
            false,
        );
    }
    if z.read("mimetype")
        .ok()
        .flatten()
        .is_some_and(|m| m.starts_with(b"application/epub+zip"))
    {
        return sniff("application/epub+zip", &["epub"], false);
    }
    if infer_word_main_part && has_alternate_word_main_part(&mut z) {
        return sniff(
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            &["docx", "docm"],
            false,
        );
    }
    sniff("application/zip", &["zip"], false)
}

/// A Word document need not store its main part under word/document.xml.
/// Match the package relationship to the explicitly typed existing main part;
/// other recognized Office layouts and EPUB keep their existing fast paths.
fn has_alternate_word_main_part(z: &mut Archive<'_>) -> bool {
    use crate::xml::{ParseOptions, parse};

    if !z.contains("_rels/.rels") || !z.contains("[Content_Types].xml") {
        return false;
    }
    let opts = ParseOptions {
        namespaces: &[
            (
                "rel",
                "http://schemas.openxmlformats.org/package/2006/relationships",
            ),
            (
                "ct",
                "http://schemas.openxmlformats.org/package/2006/content-types",
            ),
        ],
        cdata_as_text: false,
        normalize_after_unescape: false,
        raw_names: false,
    };
    let Some(rels) = z
        .read("_rels/.rels")
        .ok()
        .flatten()
        .and_then(|b| parse(&b, &opts).ok())
    else {
        return false;
    };
    let Some(types) = z
        .read("[Content_Types].xml")
        .ok()
        .flatten()
        .and_then(|b| parse(&b, &opts).ok())
    else {
        return false;
    };
    if &*rels.name != "rel:Relationships" || &*types.name != "ct:Types" {
        return false;
    }
    // The reader requires Id and selects the first existing officeDocument
    // relationship. Inference must not choose a different, later typed part.
    // Only infer an alternate layout when the metadata identifies one main
    // part unambiguously; explicit DOCX conversion is left unchanged.
    let mut document_rels = rels.children_named("rel:Relationship").filter(|r| {
        r.attr("Type") == Some("http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument")
    });
    let Some(rel) = document_rels.next() else {
        return false;
    };
    let Some(id) = rel.attr("Id") else {
        return false;
    };
    if document_rels.next().is_some()
        || id.is_empty()
        || id.chars().any(char::is_whitespace)
        || !matches!(rel.attr("TargetMode"), None | Some("Internal"))
        || rels
            .children_named("rel:Relationship")
            .filter(|r| r.attr("Id") == Some(id))
            .count()
            != 1
    {
        return false;
    }
    let Some(target) = rel.attr("Target").map(|t| t.trim_start_matches('/')) else {
        return false;
    };
    if target.is_empty() || !z.contains(target) {
        return false;
    }
    // Duplicate overrides would make the detector's type selection differ
    // from the reader's last-definition-wins content type map.
    let mut overrides = types.children_named("ct:Override").filter(|part| {
        part.attr("PartName")
            .is_some_and(|name| name.trim_start_matches('/') == target)
    });
    let Some(part) = overrides.next() else {
        return false;
    };
    overrides.next().is_none()
        && matches!(
            part.attr("ContentType"),
            Some(
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"
                    | "application/vnd.ms-word.document.macroEnabled.main+xml"
            )
        )
}

fn identify_ole(data: &[u8]) -> Option<Sniff> {
    // directory entry names are UTF-16LE; look for the stream names
    let has = |name: &str| {
        let pat: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        data.windows(pat.len()).any(|w| w == pat.as_slice())
    };
    if has("__substg1.0_") {
        Some(sniff("application/vnd.ms-outlook", &["msg"], false))
    } else if has("Workbook") || has("Book") {
        Some(sniff(
            "application/vnd.ms-excel",
            &["xls", "xlt", "xla"],
            false,
        ))
    } else if has("WordDocument") {
        Some(sniff("application/msword", &["doc"], false))
    } else if has("PowerPoint Document") {
        Some(sniff("application/vnd.ms-powerpoint", &["ppt"], false))
    } else {
        None
    }
}

fn identify_text(data: &[u8]) -> Option<Sniff> {
    let head = crate::convert::charset_sample(data);
    // UTF-16 with a byte order mark is text in that encoding
    let utf16 = match head {
        [0xff, 0xfe, a, b, ..] if (*a, *b) != (0, 0) => Some(encoding_rs::UTF_16LE),
        [0xfe, 0xff, ..] => Some(encoding_rs::UTF_16BE),
        _ => None,
    };
    // UTF-32, and UTF-16 without a byte order mark: text, classified by
    // its content (magika's labels for it are erratic)
    if utf16.is_none()
        && let Some(name) = crate::text::sniff_unicode(head)
        && let Some(text) = crate::text::decode_lossy(head, name)
    {
        return Some(classify_text(text.trim_start_matches('\u{feff}')));
    }
    let text = match (utf16, std::str::from_utf8(head)) {
        (Some(enc), _) => enc.decode_without_bom_handling(&head[2..]).0.into_owned(),
        (_, Ok(t)) => t.to_string(),
        // a split character at the sample boundary is still text
        (_, Err(e)) if e.error_len().is_none() => {
            String::from_utf8_lossy(&head[..e.valid_up_to()]).into_owned()
        }
        (_, Err(_)) => {
            // legacy-encoded text: no NUL bytes and mostly printable
            let printable = head
                .iter()
                .filter(|&&b| b >= 0x20 || matches!(b, b'\t' | b'\n' | b'\r'))
                .count();
            if head.contains(&0) || printable * 100 < head.len() * 95 {
                return None;
            }
            String::from_utf8_lossy(head).into_owned()
        }
    };
    if text.contains('\0') {
        return None;
    }
    Some(classify_text(&text))
}

/// What decoded text looks like: HTML, XML, JSON, a notebook, CSV,
/// Markdown or plain text.
fn classify_text(text: &str) -> Sniff {
    let t = text.trim_start_matches('\u{feff}').trim_start();
    // Check the JSON container before inspecting its strings for HTML:
    // notebook outputs can contain a complete rendered document. As in
    // convert_ipynb, an initial byte order mark is not part of the JSON.
    if (t.starts_with('{') || t.starts_with('['))
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(t)
    {
        if value.get("nbformat").is_some_and(|v| v.is_u64())
            && value.get("cells").is_some_and(|v| v.is_array())
        {
            return sniff("application/json", &["ipynb"], true);
        }
        return sniff("application/json", &["json"], true);
    }
    let lower: String = t.chars().take(1024).collect::<String>().to_lowercase();
    // Recognize valid feed roots whether or not their payload includes HTML.
    // Prefixes and leading XML comments otherwise leave a stream classified as plain text.
    if t.starts_with('<')
        && (lower.contains("<rss") || lower.contains("<feed") || lower.contains(":feed"))
        && crate::rss::has_feed_prefix(t)
    {
        return sniff("text/xml", &["xml"], true);
    }
    if lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || lower.contains("<head")
        || lower.contains("<body")
    {
        return sniff("text/html", &["html", "htm", "xhtml", "xht"], true);
    }
    if lower.starts_with("<?xml") || lower.starts_with("<rss") || lower.starts_with("<feed") {
        return sniff("text/xml", &["xml"], true);
    }
    if looks_like_csv(t) {
        return sniff("text/csv", &["csv"], true);
    }
    if t.starts_with("# ") || t.contains("\n## ") || t.contains("\n# ") {
        return sniff("text/markdown", &["md", "markdown"], true);
    }
    sniff("text/plain", &["txt"], true)
}

/// Try physical lines first; a quoted field can span lines or contain commas.
fn looks_like_csv(t: &str) -> bool {
    let counts: Vec<usize> = t
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(20)
        .map(|l| l.matches(',').count())
        .collect();
    (counts.len() >= 2 && counts[0] > 0 && counts.iter().all(|&c| c == counts[0]))
        || crate::plain::looks_like_quoted_csv(t)
}
