//! Keep Markdown escapes literal when a GFM bare autolink would consume them.
use std::borrow::Cow;

fn follows_prefix(token: &str, index: usize, prefix: &[u8]) -> bool {
    let Some(start) = index.checked_sub(prefix.len()) else {
        return false;
    };
    token.as_bytes()[start..index].eq_ignore_ascii_case(prefix)
        && token
            .get(..start)
            .and_then(|before| before.chars().next_back())
            .is_none_or(|ch| !ch.is_alphanumeric())
}

/// Ordinary URLs and email labels need no escaping. Only disambiguate HTTP(S)
/// and www autolinks in tokens that already contain a Markdown escape from
/// alt serialization, e.g. the closing star in `\*https://example.invalid\*`.
/// Some renderers absorb the backslash into the autolink, losing literal text.
pub(super) fn neutralize(alt: &str) -> Cow<'_, str> {
    let mut rewritten = None::<String>;
    let mut copied = 0;
    let mut offset = 0;
    for token in alt.split_inclusive(' ') {
        if token.contains('\\') {
            for (index, c) in token.char_indices() {
                let suffix = &token[index + c.len_utf8()..];
                let disambiguate = match c {
                    ':' => {
                        suffix.starts_with("//")
                            && (follows_prefix(token, index, b"http")
                                || follows_prefix(token, index, b"https"))
                    }
                    '.' => {
                        suffix.starts_with(|ch: char| ch.is_ascii_alphanumeric())
                            && follows_prefix(token, index, b"www")
                    }
                    _ => false,
                };
                if disambiguate {
                    let index = offset + index;
                    let out = rewritten.get_or_insert_with(|| String::with_capacity(alt.len()));
                    out.push_str(&alt[copied..index]);
                    out.push('\\');
                    copied = index;
                }
            }
        }
        offset += token.len();
    }
    if let Some(mut out) = rewritten {
        out.push_str(&alt[copied..]);
        Cow::Owned(out)
    } else {
        Cow::Borrowed(alt)
    }
}
