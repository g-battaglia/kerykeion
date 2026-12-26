//! Native XML escaping shared by the typed context renderers.
//!
//! Control admission, entity replacement and attribute quoting operate on
//! converted UTF-8 strings. No caller text protocol or host value enters Core.

use crate::foundation::utilities::utility_ingress::illegal_control;

/// Escape typed UTF-8 text after native control-character admission.
///
/// Controls are stripped before XML replacement. Ampersand replacement precedes
/// greater-than and less-than so newly generated entities remain intact.
/// The operation is infallible and leaves quotes and legal whitespace unchanged.
pub fn typed_text(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    append_text(&mut output, value);
    output
}

/// Quote typed UTF-8 attribute text through the same XML entity policy.
///
/// Control admission precedes escaping and newline/tab entities. Double quotes
/// choose single wrapping unless apostrophes are also present, in which case
/// double quotes become entities. The operation is infallible.
pub fn typed_attribute(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    append_attribute(&mut output, value);
    output
}

pub(super) fn append_text(output: &mut String, value: &str) {
    append_escaped(output, value, None);
}

pub(super) fn append_attribute(output: &mut String, value: &str) {
    // Control stripping and entity encoding do not change either quote's
    // presence, so choose the delimiter before copying the original text.
    let quote = if value.contains('"') && !value.contains('\'') {
        '\''
    } else {
        '"'
    };
    output.push(quote);
    append_escaped(output, value, Some(quote));
    output.push(quote);
}

fn append_escaped(output: &mut String, value: &str, quote: Option<char>) {
    // Most values are names, numbers and signs without any special character.
    let changes = |byte: u8| byte < 0x20 || matches!(byte, b'&' | b'<' | b'>' | b'"' | 0x7f);
    if !value.bytes().any(changes) {
        output.push_str(value);
        return;
    }
    let mut start = 0;
    for (index, byte) in value.bytes().enumerate() {
        let replacement = match byte {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'\n' if quote.is_some() => "&#10;",
            b'\r' if quote.is_some() => "&#13;",
            b'\t' if quote.is_some() => "&#9;",
            b'"' if quote == Some('"') => "&quot;",
            byte if illegal_control(u32::from(byte)) => "",
            _ => continue,
        };
        // Only ASCII bytes match, so every slice ends at a UTF-8 boundary.
        output.push_str(&value[start..index]);
        output.push_str(replacement);
        start = index + 1;
    }
    output.push_str(&value[start..]);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_escape_and_quote_share_source_policy() {
        assert_eq!(typed_text("a\x01<&>\"\t"), "a&lt;&amp;&gt;\"\t");
        assert_eq!(typed_attribute("a\nb\"c"), "'a&#10;b\"c'");
        assert_eq!(typed_attribute("a'b\"c"), "\"a'b&quot;c\"");
        assert_eq!(typed_text("à\x1f♑<&\x7f\r"), "à♑&lt;&amp;\r");
        assert_eq!(
            typed_attribute("à\x1f'\"\t♑\x7f\r&"),
            "\"à'&quot;&#9;♑&#13;&amp;\""
        );
    }
}
