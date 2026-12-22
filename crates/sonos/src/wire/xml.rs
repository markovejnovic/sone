//! Small helpers over `roxmltree` shared by the parsers.

use roxmltree::Node;

/// Text-escape `text` for an element body or attribute value.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// The first descendant of `node` (itself included) with local name `name`.
pub fn descendant<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.descendants()
        .find(|n| n.is_element() && n.tag_name().name() == name)
}

/// The first element child of `node` with local name `name`.
pub fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|n| n.is_element() && n.tag_name().name() == name)
}

/// The text of `node`, trimmed; `None` when empty.
pub fn text<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.text().map(str::trim).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::plain("Library", "Library")]
    #[case::markup("<DIDL a=\"b\">&'", "&lt;DIDL a=&quot;b&quot;&gt;&amp;&apos;")]
    fn escapes(#[case] input: &str, #[case] escaped: &str) {
        assert_eq!(escape(input), escaped);
    }

    #[test]
    fn escaped_text_parses_back() {
        let input = "x-rincon:RINCON_1 <&> \"q\"";
        let xml = format!("<a>{}</a>", escape(input));
        let doc = roxmltree::Document::parse(&xml).unwrap();
        assert_eq!(doc.root_element().text(), Some(input));
    }
}
