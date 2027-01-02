//! Plain text, CSV and Jupyter notebooks, as markitdown's PlainTextConverter,
//! CsvConverter and IpynbConverter.

use crate::{Document, Error, StreamInfo, text};
use std::borrow::Cow;

type Row<'a> = Vec<Cow<'a, str>>;

/// ISO-2022-JP is seven-bit, but its double-byte characters can contain
/// CSV punctuation. Only override ASCII for whole, strictly decodable
/// samples with paired JIS X 0208 shifts and returns to ASCII.
pub(super) fn decode_jis(data: &[u8], info: &StreamInfo) -> Option<String> {
    if data.len() > crate::convert::CHARSET_SAMPLE_LIMIT || !data.contains(&0x1b) {
        return None;
    }
    // The generic text converter also serves other formats such as XML.
    if info.extension.as_deref().is_some_and(|ext| {
        ![".csv", ".txt", ".text"]
            .iter()
            .any(|s| ext.eq_ignore_ascii_case(s))
    }) || info.mimetype.as_deref().is_some_and(|mime| {
        !["text/plain", "text/csv", "application/csv"]
            .iter()
            .any(|s| mime.eq_ignore_ascii_case(s))
    }) {
        return None;
    }
    let mut jis = false;
    for part in data.split(|&b| b == 0x1b).skip(1) {
        if jis {
            part.strip_prefix(b"(B")?;
        } else if !matches!(part, [b'$', b'B' | b'@', ..]) {
            return None;
        }
        jis = !jis;
    }
    if jis
        || data
            .iter()
            .any(|b| !matches!(b, b' '..=b'~' | b'\t' | b'\r' | b'\n' | 0x1b))
    {
        return None;
    }
    let decoded = text::decode(data, "iso-2022-jp")?;
    decoded
        .chars()
        .any(|c| matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヺ' | '一'..='鿿'))
        .then_some(decoded)
}

/// Decode with the stream charset (strict), else detect it.
fn decode(data: &[u8], info: &StreamInfo) -> Result<String, Error> {
    match info.charset.as_deref() {
        Some(c) => text::decode(data, c)
            .ok_or_else(|| Error::Conversion(format!("cannot decode input as {c}"))),
        None => Ok(decode_jis(data, info).unwrap_or_else(|| text::decode_detected(data))),
    }
}

pub fn convert_text(data: &[u8], info: &StreamInfo) -> Result<String, Error> {
    decode(data, info)
}

pub fn convert_csv(data: &[u8], info: &StreamInfo) -> Result<String, Error> {
    let content = decode(data, info)?;
    let mut rows = csv_rows(content.trim_start_matches('\u{feff}'));
    trim_outer_blank_rows(&mut rows);
    if rows.is_empty() {
        return Ok(String::new());
    }
    let ncols = rows.iter().map(Vec::len).max().unwrap_or(0);
    // Write straight into the final buffer. Pad missing cells on output
    // instead of allocating empty strings to extend every short row.
    let mut out = String::with_capacity(content.len());
    for (i, row) in rows.iter().enumerate() {
        if i != 0 {
            out.push('\n');
        }
        out.push('|');
        for col in 0..ncols {
            out.push(' ');
            if let Some(cell) = row.get(col) {
                push_cell(&mut out, cell);
            }
            out.push_str(" |");
        }
        if i == 0 {
            out.push_str("\n|");
            for _ in 0..ncols {
                out.push_str(" --- |");
            }
        }
    }
    Ok(out)
}

/// Escape pipes and collapse embedded line breaks as in _escape_table_cell.
fn push_cell(out: &mut String, cell: &str) {
    let mut chars = cell.chars().peekable();
    let mut backslashes = 0;
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            out.push(ch);
            backslashes += 1;
            continue;
        }
        match ch {
            '|' => {
                // Double the preceding run of backslashes, then escape the pipe.
                out.extend(std::iter::repeat_n('\\', backslashes + 1));
                out.push('|');
            }
            '\r' => {
                chars.next_if_eq(&'\n');
                out.push(' ');
            }
            '\n' => out.push(' '),
            _ => out.push(ch),
        }
        backslashes = 0;
    }
}

fn trim_outer_blank_rows(rows: &mut Vec<Row<'_>>) {
    let Some(header) = rows.iter().position(|r| !r.is_empty()) else {
        rows.clear();
        return;
    };
    let mut start = header + 1;
    while start < rows.len() && rows[start].is_empty() {
        start += 1;
    }
    let mut end = rows.len();
    while end > start && rows[end - 1].is_empty() {
        end -= 1;
    }
    rows.truncate(end);
    rows.drain(header + 1..start);
    rows.drain(..header);
}

/// For a bounded sniffing sample whose physical lines disagree, check
/// logical widths with the converter's CSV dialect (including doubled
/// quotes). Only extend detection when a field actually contains a
/// separator or a line break.
pub(super) fn looks_like_quoted_csv(sample: &str) -> bool {
    if !sample.contains('"') || !sample.contains(',') || !sample.contains(['\r', '\n']) {
        return false;
    }
    let mut width = 0;
    let mut count = 0;
    let mut quoted = false;
    for row in csv_rows(sample).iter().filter(|r| !r.is_empty()).take(20) {
        if row.len() < 2 || (width != 0 && row.len() != width) {
            return false;
        }
        width = row.len();
        count += 1;
        quoted |= row.iter().any(|field| field.contains([',', '\r', '\n']));
    }
    count >= 2 && quoted
}

/// `list(csv.reader(io.StringIO(content, newline="")))`, excel dialect.
fn csv_rows(content: &str) -> Vec<Row<'_>> {
    #[derive(PartialEq, Clone, Copy)]
    enum S {
        StartRecord,
        StartField,
        InField,
        InQuoted,
        QuoteInQuoted,
        EatCrnl,
    }
    let mut rows = Vec::new();
    let mut fields: Row<'_> = Vec::new();
    let mut field = String::new();
    let mut field_len = 0usize;
    let mut state = S::StartRecord;
    // None stands for the end-of-line sentinel fed after each line
    let process = |c: Option<char>,
                   state: &mut S,
                   fields: &mut Row<'_>,
                   field: &mut String,
                   field_len: &mut usize| {
        let nl = matches!(c, Some('\n' | '\r'));
        let save = |fields: &mut Row<'_>, field: &mut String, field_len: &mut usize| {
            fields.push(Cow::Owned(std::mem::take(field)));
            *field_len = 0;
        };
        if *state == S::StartRecord {
            if c.is_none() {
                return;
            } else if nl {
                *state = S::EatCrnl;
                return;
            }
            *state = S::StartField;
        }
        match *state {
            S::StartField => {
                if nl || c.is_none() {
                    save(fields, field, field_len);
                    *state = if c.is_none() {
                        S::StartRecord
                    } else {
                        S::EatCrnl
                    };
                } else if c == Some('"') {
                    *state = S::InQuoted;
                } else if c == Some(',') {
                    save(fields, field, field_len);
                } else {
                    field.push(c.unwrap_or_default());
                    *field_len += 1;
                    *state = S::InField;
                }
            }
            S::InField => {
                if nl || c.is_none() {
                    save(fields, field, field_len);
                    *state = if c.is_none() {
                        S::StartRecord
                    } else {
                        S::EatCrnl
                    };
                } else if c == Some(',') {
                    save(fields, field, field_len);
                    *state = S::StartField;
                } else {
                    field.push(c.unwrap_or_default());
                    *field_len += 1;
                }
            }
            S::InQuoted => match c {
                None => {}
                Some('"') => *state = S::QuoteInQuoted,
                Some(ch) => {
                    field.push(ch);
                    *field_len += 1;
                }
            },
            S::QuoteInQuoted => {
                if c == Some('"') {
                    field.push('"');
                    *field_len += 1;
                    *state = S::InQuoted;
                } else if c == Some(',') {
                    save(fields, field, field_len);
                    *state = S::StartField;
                } else if nl || c.is_none() {
                    save(fields, field, field_len);
                    *state = if c.is_none() {
                        S::StartRecord
                    } else {
                        S::EatCrnl
                    };
                } else {
                    field.push(c.unwrap_or_default());
                    *field_len += 1;
                    *state = S::InField;
                }
            }
            S::EatCrnl => {
                if c.is_none() {
                    *state = S::StartRecord;
                }
                // a character after a line break inside one line cannot
                // happen with newline="" line splitting
            }
            S::StartRecord => unreachable!(),
        }
    };
    for line in split_lines_keepends(content) {
        // Only at a record boundary can we rule out embedded commas and
        // newlines by looking at a single physical line. Borrow those cells
        // from the decoded input, keeping a blank record distinct from ",".
        if state == S::StartRecord && !line.contains('"') {
            let record = line.trim_end_matches(['\r', '\n']);
            rows.push(if record.is_empty() {
                Vec::new()
            } else {
                record.split(',').map(Cow::Borrowed).collect()
            });
            continue;
        }
        for c in line.chars() {
            process(Some(c), &mut state, &mut fields, &mut field, &mut field_len);
        }
        process(None, &mut state, &mut fields, &mut field, &mut field_len);
        if state == S::StartRecord {
            rows.push(std::mem::take(&mut fields));
        }
    }
    // end of input inside a record (quoted field or partial line)
    if field_len != 0 || state == S::InQuoted {
        fields.push(Cow::Owned(field));
        rows.push(fields);
    }
    rows
}

/// `io.StringIO(s, newline="")` iteration: lines end at \n, \r or \r\n.
fn split_lines_keepends(s: &str) -> impl Iterator<Item = &str> {
    let b = s.as_bytes();
    let mut start = 0;
    std::iter::from_fn(move || {
        if start == b.len() {
            return None;
        }
        let mut i = start;
        while i < b.len() {
            match b[i] {
                b'\n' => {
                    i += 1;
                    break;
                }
                b'\r' => {
                    i += if b.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
                    break;
                }
                _ => i += 1,
            }
        }
        let line = &s[start..i];
        start = i;
        Some(line)
    })
}

pub fn ipynb_accepts(data: &[u8], info: &StreamInfo) -> bool {
    let ext = info.extension.as_deref().unwrap_or_default().to_lowercase();
    if ext == ".ipynb" {
        return true;
    }
    let mimetype = info.mimetype.as_deref().unwrap_or_default().to_lowercase();
    if mimetype.starts_with("application/json") {
        return text::decode(data, info.charset.as_deref().unwrap_or("utf-8"))
            .is_some_and(|s| s.contains("nbformat") && s.contains("nbformat_minor"));
    }
    // The new canonical MIME route must not consume ordinary JSON that
    // merely mentions a marker. Require the top-level cell structure our
    // converter actually reads (older worksheet-based notebooks do not use
    // it). Preserve the existing generic JSON and explicit extension routes.
    if mimetype
        .split(';')
        .next()
        .is_some_and(|m| m.trim() == "application/x-ipynb+json")
    {
        return text::decode(data, info.charset.as_deref().unwrap_or("utf-8"))
            .and_then(|s| {
                serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok()
            })
            .is_some_and(|value| {
                value.get("nbformat").is_some_and(serde_json::Value::is_u64)
                    && value
                        .get("nbformat_minor")
                        .is_some_and(serde_json::Value::is_u64)
                    && value
                        .get("cells")
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(|cells| cells.iter().all(serde_json::Value::is_object))
            });
    }
    false
}

pub fn convert_ipynb(data: &[u8], charset: Option<&str>) -> Result<Document, Error> {
    let enc = charset.unwrap_or("utf-8");
    let s = text::decode(data, enc)
        .ok_or_else(|| Error::Conversion(format!("cannot decode notebook as {enc}")))?;
    let nb: serde_json::Value = serde_json::from_str(s.trim_start_matches('\u{feff}'))
        .map_err(|e| Error::Conversion(format!("invalid notebook JSON: {e}")))?;
    let bad = || Error::Conversion("Error converting .ipynb file".into());
    let mut markdown = String::new();
    // Even an empty Markdown cell participates in the join.
    let mut separator = "";
    let nb = nb.as_object().ok_or_else(bad)?;
    let mut title = None;
    let empty = Vec::new();
    let cells = match nb.get("cells") {
        None => &empty,
        Some(serde_json::Value::Array(c)) => c,
        Some(_) => return Err(bad()),
    };
    for cell in cells {
        let cell = cell.as_object().ok_or_else(bad)?;
        let cell_type = cell
            .get("cell_type")
            .and_then(|t| t.as_str())
            .unwrap_or_default();
        let fences = match cell_type {
            "markdown" => Some(("", "")),
            "code" => Some(("```python\n", "\n```")),
            "raw" => Some(("```\n", "\n```")),
            _ => None,
        };
        if let Some((open, _)) = fences {
            markdown.push_str(separator);
            markdown.push_str(open);
        }
        // Append each validated fragment directly to the output. Unknown
        // cell types still validate their source, but produce no output.
        match cell.get("source") {
            None => {}
            Some(serde_json::Value::String(s)) => {
                if fences.is_some() {
                    markdown.push_str(s);
                }
            }
            Some(serde_json::Value::Array(lines)) => {
                for line in lines {
                    let line = line.as_str().ok_or_else(bad)?;
                    if fences.is_some() {
                        markdown.push_str(line);
                    }
                    // Only array elements can be heading lines: the Python
                    // converter iterates a string source character by character.
                    if cell_type == "markdown"
                        && title.is_none()
                        && let Some(heading) = line.strip_prefix("# ")
                    {
                        title = Some(crate::pystr::strip(heading).to_string());
                    }
                }
            }
            Some(_) => return Err(bad()),
        }
        let Some((_, close)) = fences else { continue };
        markdown.push_str(close);
        separator = "\n\n";
    }
    // the notebook metadata's title wins, even when null
    if let Some(t) = nb
        .get("metadata")
        .and_then(|m| m.as_object())
        .and_then(|m| m.get("title"))
    {
        title = match t {
            serde_json::Value::Null => None,
            serde_json::Value::String(s) => Some(s.clone()),
            other => Some(other.to_string()),
        };
    }
    Ok(Document { markdown, title })
}
