//! The depth check that runs before each XML parse.
//!
//! With roxmltree 0.21.1, `Document::parse` of a document with 200,000
//! element levels stopped the process with a stack overflow, in a debug
//! build and a release build. No `Result` can catch that. `Cargo.toml` asks
//! for roxmltree 0.21.2 or later, which has no such abort. This check stays,
//! so the parser does not depend on the stack use of the XML library. This check reads the
//! text one time with no recursion and refuses a document that is too deep.

/// The largest element depth that the parser reads.
///
/// A feed of the Podcast Namespace has fewer than 10 levels. HTML in a
/// description is text or CDATA, so it adds no level.
pub const MAX_ELEMENT_DEPTH: usize = 100;

/// Returns `true` when the element depth of `xml` is larger than
/// [`MAX_ELEMENT_DEPTH`].
///
/// The check counts each start tag in the text, also one in a DOCTYPE, where
/// an entity value can hold elements. It can thus count too many levels for
/// a document that is not usual, but not too few.
pub(crate) fn is_too_deep(xml: &str) -> bool {
    let bytes = xml.as_bytes();
    let mut depth = 0_usize;
    let mut at = 0_usize;
    while let Some(offset) = find(bytes, at, b"<") {
        let rest = &bytes[offset..];
        if rest.starts_with(b"<!--") {
            at = end_after(bytes, offset + 4, b"-->");
        } else if rest.starts_with(b"<![CDATA[") {
            at = end_after(bytes, offset + 9, b"]]>");
        } else if rest.starts_with(b"<?") {
            at = end_after(bytes, offset + 2, b"?>");
        } else if rest.starts_with(b"<!") {
            // A DOCTYPE or one of its declarations. The scan continues in
            // it, so a start tag in an entity value counts.
            at = offset + 2;
        } else if rest.starts_with(b"</") {
            depth = depth.saturating_sub(1);
            at = end_after(bytes, offset + 2, b">");
        } else {
            let (end, is_empty_element) = tag_end(bytes, offset + 1);
            if !is_empty_element {
                depth += 1;
                if depth > MAX_ELEMENT_DEPTH {
                    return true;
                }
            }
            at = end;
        }
    }
    false
}

/// The offset of the first `needle` at or after `from`.
fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|position| from + position)
}

/// The offset after the first `needle` at or after `from`, or the end of
/// the text.
fn end_after(bytes: &[u8], from: usize, needle: &[u8]) -> usize {
    find(bytes, from, needle).map_or(bytes.len(), |offset| offset + needle.len())
}

/// The offset after the `>` that ends the start tag at `from`, and whether
/// the tag is an empty element (`<a/>`). A `>` in an attribute value does
/// not end the tag.
fn tag_end(bytes: &[u8], from: usize) -> (usize, bool) {
    let mut quote = None;
    let mut previous = 0_u8;
    for (index, &byte) in bytes.iter().enumerate().skip(from) {
        match quote {
            Some(open) if byte == open => quote = None,
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return (index + 1, previous == b'/'),
            Some(_) | None => {}
        }
        previous = byte;
    }
    (bytes.len(), false)
}

#[cfg(test)]
mod tests {
    use super::{MAX_ELEMENT_DEPTH, is_too_deep};

    fn nested(levels: usize) -> String {
        format!("{}{}", "<a>".repeat(levels), "</a>".repeat(levels))
    }

    #[test]
    fn the_limit_is_read_and_one_more_level_is_not() {
        assert!(!is_too_deep(&nested(MAX_ELEMENT_DEPTH)));
        assert!(is_too_deep(&nested(MAX_ELEMENT_DEPTH + 1)));
    }

    #[test]
    fn siblings_and_empty_elements_add_no_level() {
        let xml = format!(
            "<r>{}{}</r>",
            "<a>x</a>".repeat(500),
            "<b c='>'/>".repeat(500)
        );
        assert!(!is_too_deep(&xml));
    }

    #[test]
    fn a_tag_in_a_comment_cdata_or_instruction_adds_no_level() {
        let tags = "<a>".repeat(MAX_ELEMENT_DEPTH + 1);
        assert!(!is_too_deep(&format!("<r><!--{tags}--></r>")));
        assert!(!is_too_deep(&format!("<r><![CDATA[{tags}]]></r>")));
        assert!(!is_too_deep(&format!("<?x {tags}?><r/>")));
    }

    #[test]
    fn a_tag_in_an_entity_value_adds_a_level() {
        let tags = "<a>".repeat(MAX_ELEMENT_DEPTH + 2);
        let xml = format!("<!DOCTYPE r [<!ENTITY e \"{tags}\">]><r>&e;</r>");
        assert!(is_too_deep(&xml));
    }
}
