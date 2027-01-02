//! EPUB books, as markitdown's EpubConverter: metadata from the OPF
//! package document, then every spine item through the HTML converter.

use crate::xml::{self, Element, Node, ParseOptions};
use crate::zip::Archive;
use crate::{Document, Error, html, pystr, pyurl};
use std::collections::{HashMap, HashSet};

fn parse(bytes: &[u8]) -> Result<Element, Error> {
    let opts = ParseOptions {
        namespaces: &[],
        cdata_as_text: true,
        normalize_after_unescape: false,
        raw_names: true,
    };
    // EPUB package and container XML may be UTF-16 with a byte order mark.
    // The shared XML tree reader consumes UTF-8; decode here only so other
    // converters and the chapter HTML path retain their existing behavior.
    if bytes.starts_with(b"\xFF\xFE") || bytes.starts_with(b"\xFE\xFF") {
        let decoded = crate::text::decode(bytes, "utf-16")
            .ok_or_else(|| Error::Xml("invalid UTF-16 XML".into()))?;
        let expected = if bytes.starts_with(b"\xFF\xFE") {
            b"utf-16le".as_slice()
        } else {
            b"utf-16be".as_slice()
        };
        // Check the original encoding against the XML declaration before
        // passing the decoded Unicode to the shared UTF-8 tree reader.
        if let quick_xml::events::Event::Decl(decl) = quick_xml::Reader::from_str(&decoded)
            .read_event()
            .map_err(|e| Error::Xml(e.to_string()))?
            && let Some(encoding) = decl.encoding()
        {
            let encoding = encoding.map_err(|e| Error::Xml(e.to_string()))?;
            if !encoding.eq_ignore_ascii_case(b"utf-16") && !encoding.eq_ignore_ascii_case(expected)
            {
                return Err(Error::Xml(
                    "encoding does not match UTF-16 EPUB metadata".into(),
                ));
            }
        }
        xml::parse(decoded.as_bytes(), &opts)
    } else {
        xml::parse(bytes, &opts)
    }
}

/// minidom `getElementsByTagName`: descendants (and self) by qualified name.
fn by_tag<'a>(e: &'a Element, tag: &str, out: &mut Vec<&'a Element>) {
    if &*e.name == tag {
        out.push(e);
    }
    for c in e.elements() {
        by_tag(c, tag, out);
    }
}

fn collect_text(e: &Element, out: &mut String) {
    for c in &e.children {
        match c {
            Node::Text(t) => out.push_str(t),
            Node::Element(e) => collect_text(e, out),
        }
    }
}

fn element_text(e: &Element) -> Option<String> {
    let mut s = String::new();
    collect_text(e, &mut s);
    let text = pystr::strip(&s);
    if text.is_empty() {
        None
    } else if text.len() == s.len() {
        Some(s)
    } else {
        Some(text.to_string())
    }
}

fn all_texts(root: &Element, tag: &str) -> Vec<String> {
    let mut found = Vec::new();
    by_tag(root, tag, &mut found);
    found.into_iter().filter_map(element_text).collect()
}

fn first_text(root: &Element, tag: &str) -> Option<String> {
    if &*root.name == tag
        && let Some(text) = element_text(root)
    {
        return Some(text);
    }
    root.elements().find_map(|child| first_text(child, tag))
}

/// posixpath.normpath (no leading slash handling needed for zip names)
fn normpath(p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." if parts.last().is_some_and(|l| *l != "..") => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let joined = parts.join("/");
    if p.starts_with('/') {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

pub fn convert(data: &[u8], keep_data_uris: bool) -> Result<Document, Error> {
    let mut zip = Archive::new(data)?;
    let missing = |p: &str| Error::MissingPart(p.to_string());
    let container = parse(
        &zip.read("META-INF/container.xml")?
            .ok_or_else(|| missing("META-INF/container.xml"))?,
    )?;
    let mut rootfiles = Vec::new();
    by_tag(&container, "rootfile", &mut rootfiles);
    let opf_path = rootfiles
        .first()
        .ok_or_else(|| missing("rootfile"))?
        .attr("full-path")
        .unwrap_or_default()
        .to_string();
    let opf = parse(&zip.read(&opf_path)?.ok_or_else(|| missing(&opf_path))?)?;
    let first = |tag: &str| first_text(&opf, tag);
    let title = first("dc:title");
    let metadata: Vec<(&str, Option<String>)> = vec![
        ("Title", title.clone()),
        ("Authors", Some(all_texts(&opf, "dc:creator").join(", "))),
        ("Language", first("dc:language")),
        ("Publisher", first("dc:publisher")),
        ("Date", first("dc:date")),
        ("Description", first("dc:description")),
        ("Identifier", first("dc:identifier")),
    ];
    let mut items = Vec::new();
    by_tag(&opf, "item", &mut items);
    // Only the spine determines reading order. Index borrowed attributes
    // once; a later occurrence of the same ID still replaces its href.
    let mut manifest = HashMap::with_capacity(items.len());
    for item in items {
        let id = item.attr("id").unwrap_or_default();
        let href = item.attr("href").unwrap_or_default();
        manifest.insert(id, href);
    }
    let mut refs = Vec::new();
    by_tag(&opf, "itemref", &mut refs);
    let base = opf_path.rsplit_once('/').map_or("", |(d, _)| d);
    let names: HashSet<_> = zip.names().into_iter().collect();
    let spine: Vec<String> = refs
        .iter()
        .filter_map(|r| manifest.get(r.attr("idref").unwrap_or_default()))
        .map(|&href| {
            let mut candidates: Vec<String> = Vec::new();
            for cand in [pyurl::unquote(href, false), href.to_string()] {
                let joined = if base.is_empty() {
                    cand
                } else {
                    format!("{base}/{cand}")
                };
                let resolved = normpath(&joined);
                if !candidates.contains(&resolved) {
                    candidates.push(resolved);
                }
            }
            candidates
                .iter()
                .find(|c| names.contains(*c))
                .cloned()
                .unwrap_or_else(|| candidates[0].clone())
        })
        .collect();
    let mut markdown = metadata
        .into_iter()
        .filter_map(|(k, v)| v.filter(|v| !v.is_empty()).map(|v| format!("**{k}:** {v}")))
        .collect::<Vec<_>>()
        .join("\n");
    for file in spine {
        if let Some(bytes) = zip.read(&file)? {
            let md = html::convert(&bytes, None, keep_data_uris).markdown;
            // Preserve the separator for each existing spine member, even
            // when metadata or the chapter is empty. Append borrowed text
            // instead of retaining a second copy of every chapter.
            markdown.push_str("\n\n");
            markdown.push_str(pystr::strip(&md));
        }
    }
    Ok(Document { markdown, title })
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    #[test]
    fn spine_order_and_decoded_href_precedence_are_preserved() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let container = r#"<container><rootfiles><rootfile full-path="OEBPS/book.opf"/></rootfiles></container>"#;
        let package = r#"<package xmlns:dc="http://purl.org/dc/elements/1.1/">
            <metadata><dc:title>Book</dc:title></metadata>
            <manifest><item id="b" href="part%202.xhtml"/><item id="a" href="part%201.xhtml"/></manifest>
            <spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#;
        for (name, text) in [
            ("META-INF/container.xml", container),
            ("OEBPS/book.opf", package),
            ("OEBPS/part%201.xhtml", "<p>Alternate</p>"),
            ("OEBPS/part%202.xhtml", "<p>Second</p>"),
            ("OEBPS/part 1.xhtml", "<p>First</p>"),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let book = super::convert(&bytes, false).unwrap();
        assert_eq!(book.markdown, "**Title:** Book\n\nFirst\n\nSecond");
    }
}
