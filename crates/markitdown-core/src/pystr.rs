//! Python `str` whitespace semantics, which the reference implementation's
//! output depends on (`str.strip()`, `str.rstrip()`, `str.isspace()`).

/// `str.isspace()` for one character. Rust's `char::is_whitespace` lacks the
/// four information separators U+001C..U+001F that Python counts.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// `str.strip(" \t\r\n")`
pub fn strip_ascii_ws(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\r', '\n'])
}

/// markitdown's final normalisation: right-strip every line and squeeze
/// runs of three or more newlines down to two. In place: it only removes
/// bytes, so a large output is never held twice.
pub fn normalize_output(s: String) -> String {
    let mut bytes = s.into_bytes();
    let n = bytes.len();
    let (mut read, mut write, mut newlines) = (0, 0, 0);
    loop {
        let end = bytes[read..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(n, |i| read + i);
        // re.split(r"\r?\n") also eats the '\r' before a '\n'
        let mut line_end = end;
        if end < n && line_end > read && bytes[line_end - 1] == b'\r' {
            line_end -= 1;
        }
        // the line is whole UTF-8 (split at '\n'), and write <= read
        let keep = rstrip(std::str::from_utf8(&bytes[read..line_end]).unwrap()).len();
        if keep > 0 {
            newlines = 0;
            bytes.copy_within(read..read + keep, write);
            write += keep;
        }
        if end == n {
            break;
        }
        // re.sub(r"\n{3,}", "\n\n")
        newlines += 1;
        if newlines <= 2 {
            bytes[write] = b'\n';
            write += 1;
        }
        read = end + 1;
    }
    bytes.truncate(write);
    String::from_utf8(bytes).expect("only whole lines and newlines were kept")
}

/// `str.splitlines()`
pub fn splitlines(s: &str) -> Vec<&str> {
    splitlines_iter(s).collect()
}

/// Iterate Python line boundaries without storing borrowed slices.
pub fn splitlines_iter(s: &str) -> impl Iterator<Item = &str> {
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    std::iter::from_fn(move || {
        while let Some((i, c)) = it.next() {
            let end = match c {
                '\r' => {
                    if let Some(&(_, '\n')) = it.peek() {
                        it.next();
                        i + 2
                    } else {
                        i + 1
                    }
                }
                '\n' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}'
                | '\u{2029}' => i + c.len_utf8(),
                _ => continue,
            };
            let line = &s[start..i];
            start = end;
            return Some(line);
        }
        if start < s.len() {
            let line = &s[start..];
            start = s.len();
            Some(line)
        } else {
            None
        }
    })
}

/// `textwrap.dedent()`
pub fn dedent(text: &str) -> String {
    // whitespace-only lines are emptied and do not count for the margin
    let blank = |l: &str| !l.is_empty() && l.chars().all(|c| c == ' ' || c == '\t');
    let mut margin: Option<&str> = None;
    let mut blank_bytes = 0;
    let mut nonblank = 0;
    for l in text.split('\n') {
        if l.is_empty() || blank(l) {
            blank_bytes += l.len();
            continue;
        }
        nonblank += 1;
        let indent = &l[..l.len() - l.trim_start_matches([' ', '\t']).len()];
        margin = Some(match margin {
            None => indent,
            Some(m) if indent.starts_with(m) => m,
            Some(m) if m.starts_with(indent) => indent,
            Some(m) => {
                let common = m
                    .chars()
                    .zip(indent.chars())
                    .take_while(|(a, b)| a == b)
                    .count();
                &m[..common]
            }
        });
    }
    let margin = margin.unwrap_or("");
    // Every nonblank line starts with the common margin. Size the
    // result exactly and stream lines without either pointer list.
    let mut out = String::with_capacity(text.len() - blank_bytes - nonblank * margin.len());
    for (i, l) in text.split('\n').enumerate() {
        if i != 0 {
            out.push('\n');
        }
        if !blank(l) {
            out.push_str(l.strip_prefix(margin).unwrap_or(l));
        }
    }
    out
}

/// `str(float)` as CPython prints it.
pub fn float_repr(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    // Rust's shortest {:e} rounds decimal ties up. serde_json's shortest
    // digits use ties-to-even like CPython, but its notation cutoffs differ.
    let repr = serde_json::to_string(&v).expect("a finite f64 is a JSON number");
    let (mantissa, exp) = repr.split_once('e').unwrap_or((&repr, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let (sign, mantissa) = mantissa
        .strip_prefix('-')
        .map_or(("", mantissa), |m| ("-", m));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return format!("{sign}0.0");
    }
    let point = mantissa.find('.').unwrap_or(mantissa.len());
    let leading_zeros = digits.len() - significant.len();
    let decpt = exp + point as i32 - leading_zeros as i32;
    let digits = significant.trim_end_matches('0');
    if (-4 < decpt) && (decpt <= 16) {
        let d = digits.len() as i32;
        let s = if decpt <= 0 {
            format!("0.{}{digits}", "0".repeat((-decpt) as usize))
        } else if decpt >= d {
            format!("{digits}{}.0", "0".repeat((decpt - d) as usize))
        } else {
            format!(
                "{}.{}",
                &digits[..decpt as usize],
                &digits[decpt as usize..]
            )
        };
        format!("{sign}{s}")
    } else {
        let m = if digits.len() > 1 {
            format!("{}.{}", &digits[..1], &digits[1..])
        } else {
            digits.to_string()
        };
        let exp = decpt - 1;
        format!(
            "{sign}{m}e{}{:02}",
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedent_preserves_python_line_and_margin_semantics() {
        for (input, expected) in [
            ("", ""),
            ("\n", "\n"),
            ("  \n\t \n", "\n\n"),
            ("  alpha\n    β\n  gamma\n", "alpha\n  β\ngamma\n"),
            ("\talpha\n\t β\n\t\n", "alpha\n β\n\n"),
            (" \talpha\n  β\n", "\talpha\n β\n"),
            ("  a\n b\n", "  a\n b\n"),
            ("  a\r\n  b\r\n", "a\r\nb\r\n"),
            ("    α\n     🧪\n   \n", "α\n 🧪\n\n"),
            ("x\n  y\n", "x\n  y\n"),
            ("\t\n\n", "\n\n"),
        ] {
            assert_eq!(dedent(input), expected);
        }
    }

    #[test]
    fn float_repr_uses_python_ties_and_notation() {
        // Chart values exactly halfway between two shortest representations.
        for (value, expected) in [
            (1e15 + 0.25, "1000000000000000.2"),
            (1e15 + 0.75, "1000000000000000.8"),
            (-140_737_488_355_328.0 - 0.125, "-140737488355328.12"),
            (140_737_488_355_328.0 + 0.375, "140737488355328.38"),
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.25e-5, "1.25e-05"),
            (1.25e-4, "0.000125"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (f64::from_bits(1), "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
            (f64::NAN, "nan"),
        ] {
            assert_eq!(float_repr(value), expected);
        }
    }

    #[test]
    fn normalize_output_matches_markitdown() {
        // re.split(r"\r?\n"), rstrip each line, re.sub(r"\n{3,}", "\n\n"),
        // as Python computes it for these inputs
        for (input, want) in [
            ("a  \r\nb\t\n\n\n\nc\u{3000}\n", "a\nb\n\nc\n"),
            ("\n\n\nx", "\n\nx"),
            ("x \u{a0}\n \n \n \ny", "x\n\ny"),
            ("only\r", "only"),
            ("a\r\r\nb", "a\nb"),
            ("", ""),
            ("   ", ""),
            ("z\n\n", "z\n\n"),
        ] {
            assert_eq!(normalize_output(input.to_string()), want, "{input:?}");
        }
    }
}
