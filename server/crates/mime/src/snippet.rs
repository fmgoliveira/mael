//! Visible-text extraction and snippets (quoted replies removed).

use ammonia::Builder;

/// Maximum snippet length in characters.
pub const SNIPPET_LEN: usize = 200;

/// Replaces common HTML entities with their characters.
pub(crate) fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let decoded = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ => ent
                .strip_prefix('#')
                .and_then(|n| {
                    if let Some(h) = n.strip_prefix(['x', 'X']) {
                        u32::from_str_radix(h, 16).ok()
                    } else {
                        n.parse().ok()
                    }
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Converts HTML to plain text, dropping scripts, styles and quoted blocks (`<blockquote>`),
/// with line breaks at block boundaries.
pub fn html_to_text(html: &str) -> String {
    let mut marked = String::with_capacity(html.len() + 64);
    // Mark block boundaries with a private-use char that survives tag stripping.
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let rest = &lower[i + 1..];
            let name_end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '/'))
                .unwrap_or(rest.len());
            let name = rest[..name_end].trim_start_matches('/');
            if matches!(
                name,
                "br" | "p"
                    | "div"
                    | "tr"
                    | "li"
                    | "hr"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "table"
            ) {
                marked.push('\u{E000}');
            }
        }
        // Copy one UTF-8 char.
        let ch_len = html[i..].chars().next().map_or(1, char::len_utf8);
        marked.push_str(&html[i..i + ch_len]);
        i += ch_len;
    }
    let stripped = Builder::empty()
        .tag_attributes(Default::default())
        .clean_content_tags(
            ["script", "style", "blockquote", "head", "title"]
                .into_iter()
                .collect(),
        )
        .clean(&marked)
        .to_string();
    decode_entities(&stripped).replace('\u{E000}', "\n")
}

/// Removes quoted history and signatures-of-replies from plain text: `> ` lines, the
/// "On ... wrote:" attribution (and its Portuguese, Spanish, French, German forms),
/// "-----Original Message-----", and Outlook's `From:/Sent:` header block.
pub fn strip_quoted_text(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut kept: Vec<&str> = Vec::new();
    let mut idx = 0;
    while idx < lines.len() {
        let line = lines[idx].trim();
        if is_quote_start(&lines, idx) {
            break;
        }
        if !line.starts_with('>') {
            kept.push(lines[idx]);
        }
        idx += 1;
    }
    kept.join("\n")
}

fn is_attribution_end(line: &str) -> bool {
    let l = line.trim_end().to_lowercase();
    // "... wrote:", "... schrieb Name <addr>:", "... a écrit :" and so on.
    l.ends_with([':', '：'])
        && [
            " wrote",
            " escreveu",
            " escribió",
            " a écrit",
            " schrieb",
            " ha scritto",
            " schreef",
            "写道",
        ]
        .iter()
        .any(|verb| l.contains(verb))
}

fn is_attribution_start(line: &str) -> bool {
    let l = line.trim_start().to_lowercase();
    ["on ", "em ", "el ", "le ", "am ", "il ", "op "]
        .iter()
        .any(|s| l.starts_with(s))
}

fn is_quote_start(lines: &[&str], idx: usize) -> bool {
    let line = lines[idx].trim();
    let lower = line.to_lowercase();
    // "On Tue, 3 Dec 2024, Alice <a@x> wrote:" possibly wrapped over two or three lines.
    if is_attribution_start(line) {
        for span in 1..=3 {
            if idx + span <= lines.len() {
                let joined = lines[idx..idx + span].join(" ");
                if is_attribution_end(&joined) && joined.len() < 300 {
                    return true;
                }
            }
        }
    }
    if lower.starts_with("-----original message")
        || lower.starts_with("----- original message")
        || lower.starts_with("-------- original message")
        || lower.starts_with("-----mensagem original")
        || lower.starts_with("________________________________")
    {
        return true;
    }
    if lower.starts_with("from:") || lower.starts_with("de:") || lower.starts_with("von:") {
        // Outlook header block: From: then Sent:/Date:/To: within the next lines.
        let next: String = lines[idx + 1..lines.len().min(idx + 5)]
            .join("\n")
            .to_lowercase();
        if [
            "sent:",
            "date:",
            "enviada em:",
            "enviado:",
            "gesendet:",
            "envoyé :",
            "to:",
        ]
        .iter()
        .any(|k| next.contains(k))
        {
            return true;
        }
    }
    false
}

/// Builds the preview: visible text, quoted replies removed, whitespace collapsed, ~200 chars.
/// Prefers the plain-text part; falls back to the HTML body.
pub fn make_snippet(text: Option<&str>, html: Option<&str>) -> String {
    let source = match (text, html) {
        (Some(t), _) if !t.trim().is_empty() => t.to_owned(),
        (_, Some(h)) => html_to_text(h),
        _ => return String::new(),
    };
    let mut stripped = strip_quoted_text(&source);
    if stripped.trim().is_empty() {
        // A message that is only a quote (forward) still deserves a preview.
        stripped = source;
    }
    let collapsed = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&collapsed, SNIPPET_LEN)
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_quote_lines_and_attribution() {
        let t = "Sounds good, see you then.\n\nOn Tue, Dec 3, 2024 at 9:00 AM Alice <a@x.com>\nwrote:\n> original\n> text";
        assert_eq!(make_snippet(Some(t), None), "Sounds good, see you then.");
    }

    #[test]
    fn strips_outlook_header_block() {
        let t = "Thanks!\n\nFrom: Bob <bob@x.com>\nSent: Monday, December 2, 2024 10:00 AM\nTo: me\nSubject: Re: hi\n\nold text";
        assert_eq!(make_snippet(Some(t), None), "Thanks!");
    }

    #[test]
    fn other_languages() {
        assert_eq!(make_snippet(Some("Obrigado!\n\nEm seg., 2 de dez. de 2024 às 10:00, Ana <a@x.pt> escreveu:\n> oi"), None), "Obrigado!");
        assert_eq!(
            make_snippet(
                Some("Danke\n\nAm 02.12.2024 um 10:00 schrieb Ana <a@x.de>:\n> hi"),
                None
            ),
            "Danke"
        );
    }

    #[test]
    fn html_drops_blockquote_script_style() {
        let h = "<style>p{}</style><p>Hello &amp; welcome</p><script>alert(1)</script><blockquote>old</blockquote>";
        assert_eq!(make_snippet(None, Some(h)), "Hello & welcome");
    }

    #[test]
    fn collapses_whitespace_and_truncates() {
        let long = "word ".repeat(100);
        let s = make_snippet(Some(&long), None);
        assert_eq!(s.chars().count(), SNIPPET_LEN);
        assert!(s.ends_with('…'));
        assert_eq!(make_snippet(Some("a \n\n\t b"), None), "a b");
    }

    #[test]
    fn pure_forward_keeps_preview() {
        assert_eq!(make_snippet(Some("> quoted only"), None), "> quoted only");
    }

    #[test]
    fn entity_decoding() {
        assert_eq!(
            decode_entities("a &lt;b&gt; &#65;&#x42; &bogus; &"),
            "a <b> AB &bogus; &"
        );
    }
}
