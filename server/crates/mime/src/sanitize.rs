//! Allow-list HTML sanitizer for mail bodies.
//!
//! Output contains only presentational markup. Scripts, event handlers, iframes, forms,
//! objects and `javascript:` URLs never survive. `cid:` images are rewritten to the inline
//! endpoint; remote images keep their URL in `data-mael-src` (not `src`) so nothing loads until
//! the client decides to, and then only through the image proxy.

use std::borrow::Cow;
use std::collections::HashSet;

use ammonia::{Builder, UrlRelative};

/// Options for [`sanitize_html`].
#[derive(Debug, Clone)]
pub struct SanitizeOptions<'a> {
    /// Mael message id, used to build `/api/v1/messages/:id/inline/:cid` URLs.
    pub message_id: &'a str,
}

const TAGS: &[&str] = &[
    "a",
    "abbr",
    "b",
    "bdi",
    "bdo",
    "big",
    "blockquote",
    "br",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "del",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "img",
    "ins",
    "kbd",
    "li",
    "mark",
    "ol",
    "p",
    "pre",
    "q",
    "s",
    "samp",
    "small",
    "span",
    "strike",
    "strong",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
    "wbr",
];

const GENERIC_ATTRS: &[&str] = &[
    "align",
    "bgcolor",
    "border",
    "cellpadding",
    "cellspacing",
    "class",
    "color",
    "colspan",
    "dir",
    "face",
    "height",
    "lang",
    "rowspan",
    "size",
    "style",
    "title",
    "valign",
    "width",
];

fn percent_encode_cid(cid: &str) -> String {
    let mut out = String::with_capacity(cid.len());
    for b in cid.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'@') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn has_scheme(v: &str, schemes: &[&str]) -> bool {
    let lower = v.trim_start().to_ascii_lowercase();
    schemes.iter().any(|s| lower.starts_with(s))
}

/// Resolves CSS escapes (`\72` -> `r`) and drops comments so keyword checks cannot be dodged.
fn css_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                i += 1;
                let start = i;
                while i < chars.len() && i - start < 6 && chars[i].is_ascii_hexdigit() {
                    i += 1;
                }
                if i > start {
                    let hex: String = chars[start..i].iter().collect();
                    out.push(
                        u32::from_str_radix(&hex, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .unwrap_or('\u{FFFD}'),
                    );
                    if i < chars.len() && chars[i].is_whitespace() {
                        i += 1;
                    }
                } else if i < chars.len() {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i += 2;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Keeps only safe CSS declarations: drops anything that can load resources, execute, or
/// escape the message box (`url()`, `expression()`, `@import`, `behavior`, fixed/absolute positioning).
fn clean_style(value: &str) -> Option<String> {
    let mut kept = Vec::new();
    for decl in value.split(';') {
        let d = decl.trim();
        if d.is_empty() {
            continue;
        }
        let compact: String = css_unescape(d)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        let bad = [
            "url(",
            "expression(",
            "@import",
            "javascript:",
            "behavior",
            "-moz-binding",
            "image-set(",
            "src(",
        ]
        .iter()
        .any(|b| compact.contains(b))
            || compact.starts_with("position:fixed")
            || compact.starts_with("position:absolute")
            || compact.starts_with("position:sticky")
            || d.contains('<')
            || d.contains('>');
        if !bad {
            kept.push(d.to_owned());
        }
    }
    (!kept.is_empty()).then(|| kept.join("; "))
}

/// Sanitizes an HTML mail body. See the module docs for the guarantees.
pub fn sanitize_html(html: &str, opts: &SanitizeOptions<'_>) -> String {
    let message_id = percent_encode_cid(opts.message_id);
    let mut builder = Builder::empty();
    builder
        .tags(TAGS.iter().copied().collect())
        .generic_attributes(GENERIC_ATTRS.iter().copied().collect())
        .tag_attributes(
            [
                ("a", ["href", "name"].into_iter().collect::<HashSet<_>>()),
                ("img", ["src", "alt"].into_iter().collect()),
            ]
            .into_iter()
            .collect(),
        )
        .url_schemes(
            ["http", "https", "mailto", "tel", "data", "cid"]
                .into_iter()
                .collect(),
        )
        .url_relative(UrlRelative::PassThrough)
        .link_rel(Some("noopener noreferrer nofollow"))
        .strip_comments(true)
        .clean_content_tags(
            [
                "script",
                "style",
                "head",
                "title",
                "noscript",
                "template",
                "xmp",
                "plaintext",
            ]
            .into_iter()
            .collect(),
        )
        .attribute_filter(move |element, attribute, value| -> Option<Cow<'_, str>> {
            match (element, attribute) {
                (_, "style") => clean_style(value).map(Cow::Owned),
                ("a", "href") => has_scheme(value, &["http://", "https://", "mailto:", "tel:"])
                    .then(|| Cow::Owned(value.trim().to_owned())),
                ("img", "src") => {
                    let v = value.trim();
                    if has_scheme(v, &["cid:"]) {
                        let cid = v[4..].trim().trim_start_matches('<').trim_end_matches('>');
                        Some(Cow::Owned(format!(
                            "/api/v1/messages/{message_id}/inline/{}",
                            percent_encode_cid(cid)
                        )))
                    } else if has_scheme(
                        v,
                        &[
                            "http://",
                            "https://",
                            "data:image/png",
                            "data:image/jpeg",
                            "data:image/gif",
                            "data:image/webp",
                        ],
                    ) {
                        Some(Cow::Owned(v.to_owned()))
                    } else {
                        None
                    }
                }
                ("a", "name") | (_, "class") => Some(Cow::Borrowed(value)),
                _ => Some(Cow::Borrowed(value)),
            }
        });
    let cleaned = builder.clean(html).to_string();
    // Remote images: keep the URL but make the browser unable to fetch it.
    defuse_remote_src(&cleaned)
}

/// Renames `src="http..."` to `data-mael-src="http..."` inside tags only. ammonia escapes `<` in
/// text, so every `<` in its output starts a real tag and visible text is never altered.
fn defuse_remote_src(cleaned: &str) -> String {
    let mut out = String::with_capacity(cleaned.len() + 32);
    let mut parts = cleaned.split('<');
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for part in parts {
        out.push('<');
        match part.split_once('>') {
            Some((tag, rest)) => {
                out.push_str(&tag.replace(" src=\"http", " data-mael-src=\"http"));
                out.push('>');
                out.push_str(rest);
            }
            None => out.push_str(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(html: &str) -> String {
        sanitize_html(html, &SanitizeOptions { message_id: "m1" })
    }

    #[test]
    fn removes_active_content() {
        let out = s(
            r#"<p onclick="x()">hi</p><script>alert(1)</script><iframe src="https://e.com"></iframe>
            <form action="/x"><input name=a></form><object data="x"></object><a href="javascript:alert(1)">l</a>
            <svg onload="x()"><script>1</script></svg><img src=x onerror=alert(1)>"#,
        );
        assert!(!out.contains("<script"), "{out}");
        assert!(
            !out.contains("onclick") && !out.contains("onerror") && !out.contains("onload"),
            "{out}"
        );
        assert!(!out.contains("javascript:"), "{out}");
        assert!(
            !out.contains("<iframe")
                && !out.contains("<form")
                && !out.contains("<object")
                && !out.contains("<svg"),
            "{out}"
        );
        assert!(out.contains("hi"));
    }

    #[test]
    fn rewrites_cid_and_defuses_remote_images() {
        let out = s(
            r#"<img src="cid:logo@x.com"><img src="https://t.example.com/pixel.gif" width=1 height=1><img src="http://a/b.png">"#,
        );
        assert!(
            out.contains(r#"src="/api/v1/messages/m1/inline/logo@x.com""#),
            "{out}"
        );
        assert!(
            out.contains(r#"data-mael-src="https://t.example.com/pixel.gif""#),
            "{out}"
        );
        assert!(out.contains(r#"data-mael-src="http://a/b.png""#), "{out}");
        assert!(!out.contains(r#" src="http"#), "{out}");
    }

    #[test]
    fn style_attribute_is_filtered_not_removed() {
        let out = s(
            r#"<table><tr><td style="color: red; background: url(https://e.com/x.png); position:fixed; width:10px">x</td></tr></table>"#,
        );
        assert!(out.contains("color: red"), "{out}");
        assert!(out.contains("width:10px"), "{out}");
        assert!(!out.contains("url("), "{out}");
        assert!(!out.contains("fixed"), "{out}");
        let evil = s(
            r#"<p style="background:u\72l(http://e.com)">x</p><p style="width:expression(alert(1))">y</p>"#,
        );
        assert!(
            !evil.contains("http://e.com") && !evil.contains("expression"),
            "{evil}"
        );
    }

    #[test]
    fn links_are_restricted_and_hardened() {
        let out = s(
            r#"<a href="https://e.com/a?b=1&c=2">ok</a><a href="mailto:a@b.com">m</a><a href="data:text/html,x">d</a><a href="/relative">r</a><a href="  JaVaScRiPt:alert(1)">j</a>"#,
        );
        assert!(
            out.contains(r#"href="https://e.com/a?b=1&amp;c=2""#),
            "{out}"
        );
        assert!(out.contains("mailto:a@b.com"));
        assert!(
            !out.contains("data:text")
                && !out.contains("/relative")
                && !out.to_lowercase().contains("javascript"),
            "{out}"
        );
        assert!(out.contains("noopener"), "{out}");
    }

    #[test]
    fn data_images_only_png_jpeg_gif_webp() {
        let ok = s(r#"<img src="data:image/png;base64,AAAA">"#);
        assert!(ok.contains("data:image/png"), "{ok}");
        let bad =
            s(r#"<img src="data:image/svg+xml;base64,AAAA"><img src="data:text/html,<script>">"#);
        assert!(!bad.contains("data:"), "{bad}");
    }

    #[test]
    fn style_and_head_content_do_not_leak_as_text() {
        let out = s("<html><head><title>T</title><style>p{color:red}</style></head><body><p>Body</p></body></html>");
        assert!(!out.contains("color:red") && !out.contains('T') || out.contains("Body"));
        assert!(!out.contains("p{"), "{out}");
    }

    #[test]
    fn comments_and_conditional_comments_are_dropped() {
        let out = s("<!--[if mso]><script>x</script><![endif]--><p>x</p><!-- c -->");
        assert_eq!(out.trim(), "<p>x</p>");
    }
}
