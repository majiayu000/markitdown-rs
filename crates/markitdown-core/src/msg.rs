//! Outlook .msg files, as markitdown's OutlookMsgConverter: sender,
//! recipients and subject from the MAPI string properties, then the body.

use crate::ole::Ole;
use crate::{Document, Error, StreamInfo, pystr, text};

/// Windows code pages Python names differently from `cp<N>`.
fn codepage_codec(cp: u32) -> Option<String> {
    let name = match cp {
        0 => return None,
        708 | 28596 => "iso8859-6",
        20127 => "ascii",
        20866 => "koi8-r",
        21866 => "koi8-u",
        28591 => "iso8859-1",
        28592 => "iso8859-2",
        28593 => "iso8859-3",
        28594 => "iso8859-4",
        28595 => "iso8859-5",
        28597 => "iso8859-7",
        // ISO-8859-8-I uses the same byte mapping in logical order.
        28598 | 38598 => "iso8859-8",
        28599 => "iso8859-9",
        28603 => "iso8859-13",
        28605 => "iso8859-15",
        10000 => "mac-roman",
        50220..=50222 => "iso2022-jp",
        51932 => "euc-jp",
        51936 => "gb2312",
        51949 => "euc-kr",
        54936 => "gb18030",
        65001 => "utf-8",
        _ => return Some(format!("cp{cp}")),
    };
    Some(name.to_string())
}

fn read_stream(ole: &Ole, name: &str) -> Option<Vec<u8>> {
    ole.read_stream(name)
}

/// The message and Internet code pages are the only PT_LONG properties
/// used by the converter. Retain the last value for each, without indexing
/// unrelated properties.
fn codepage_properties(ole: &Ole) -> (Option<u32>, Option<u32>) {
    let Some(data) = read_stream(ole, "__properties_version1.0") else {
        return (None, None);
    };
    let mut message = None;
    let mut internet = None;
    let mut off = 32;
    while off + 16 <= data.len() {
        let tag = u32::from_le_bytes(data[off..off + 4].try_into().unwrap_or_default());
        let value = u32::from_le_bytes(data[off + 8..off + 12].try_into().unwrap_or_default());
        match tag {
            0x3ffd_0003 => message = Some(value),
            0x3fde_0003 => internet = Some(value),
            _ => {}
        }
        off += 16;
    }
    (message, internet)
}

/// PT_UNICODE (001F), else PT_STRING8 (001E) in the declared code page.
fn property(ole: &Ole, tag: &str, encoding: Option<&str>) -> Option<String> {
    if let Some(data) = read_stream(ole, &format!("__substg1.0_{tag}001F")) {
        let s = encoding_rs::UTF_16LE
            .decode_without_bom_handling_and_without_replacement(&data)
            .filter(|_| data.len() % 2 == 0)
            .map(|c| c.into_owned())
            .or_else(|| String::from_utf8(data.clone()).ok())
            .unwrap_or_else(|| String::from_utf8_lossy(&data).replace('\u{fffd}', ""));
        let s = pystr::strip(&s).to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    let data = read_stream(ole, &format!("__substg1.0_{tag}001E"))?;
    let end = data.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    let data = &data[..end];
    if data.is_empty() {
        return None;
    }
    if let Some(s) = encoding.and_then(|e| text::decode(data, e)) {
        return Some(pystr::strip(&s).to_string());
    }
    Some(pystr::strip(&text::decode_detected(data)).to_string())
}

pub fn accepts(data: &[u8], info: &StreamInfo) -> bool {
    let ext = info.extension.as_deref().unwrap_or_default().to_lowercase();
    if ext == ".msg"
        || info
            .mimetype
            .as_deref()
            .unwrap_or_default()
            .to_lowercase()
            .starts_with("application/vnd.ms-outlook")
    {
        return true;
    }
    // olefile.isOleFile wants at least 1536 bytes
    if data.len() < 1536 {
        return false;
    }
    let Ok(ole) = Ole::open(data) else {
        return false;
    };
    let names = ole.stream_paths();
    names.iter().any(|n| n.contains("__properties_version1.0"))
        && names
            .iter()
            .any(|n| n.contains("__recip_version1.0_#00000000"))
}

pub fn convert(data: &[u8]) -> Result<Document, Error> {
    let ole = Ole::open(data).map_err(|e| Error::Conversion(format!("not an OLE file: {e}")))?;
    let (message_cp, internet_cp) = codepage_properties(&ole);
    let known = |c: Option<String>| c.filter(|name| text::decode(b"", name).is_some());
    let message = known(message_cp.and_then(codepage_codec));
    let internet = known(internet_cp.and_then(codepage_codec));
    let header_enc = message.clone().or(internet.clone());
    let body_enc = internet.or(message);
    let mut md = String::from("# Email Message\n\n");
    let mut subject = None;
    for (key, tag) in [("From", "0C1F"), ("To", "0E04"), ("Subject", "0037")] {
        let value = property(&ole, tag, header_enc.as_deref());
        if let Some(v) = value.as_ref().filter(|v| !v.is_empty()) {
            md.push_str(&format!("**{key}:** {v}\n"));
        }
        if key == "Subject" {
            subject = value;
        }
    }
    md.push_str("\n## Content\n\n");
    if let Some(body) = property(&ole, "1000", body_enc.as_deref()) {
        md.push_str(&body);
    }
    Ok(Document {
        markdown: pystr::strip(&md).to_string(),
        title: subject,
    })
}
