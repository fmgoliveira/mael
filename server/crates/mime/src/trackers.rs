//! Known email trackers: tracking pixels, hidden beacons and click-tracking links.
//!
//! Pure functions over a message's sanitized HTML. Only hosts are reported, never full URLs,
//! because tracking URLs carry identifiers of the recipient. The lists are a heuristic: a message
//! can contain trackers that are not listed here.

use mael_proto::{TrackerHit, TrackerKind};

/// Most hits kept for one message.
pub const MAX_HITS: usize = 20;

/// Hosts (and optionally a path prefix) of well-known tracking pixels and analytics beacons.
/// A host without a dot matches as a substring of the host name.
pub const PIXEL_TRACKERS: &[(&str, &str)] = &[
    ("google-analytics.com", ""),
    ("googletagmanager.com", ""),
    ("doubleclick.net", ""),
    ("facebook.com", "/tr"),
    ("list-manage.com", "/track"),
    ("mandrillapp.com", "/track"),
    ("sendgrid.net", "/wf/open"),
    ("convertkit.com", "/open"),
    ("mailtrack.io", ""),
    ("mixpanel.com", ""),
    ("track.hubspot.com", ""),
    ("hubspotemail.net", "/e2t"),
    ("sidekickopen", ""),
    ("pixel.watch", ""),
    ("open.mailgun", ""),
    ("email.mailchimpapp.com", "/track"),
    ("links.iterable.com", "/api/track"),
    ("cmail19.com", "/t/"),
];

/// Hosts (and path prefix) of click-tracking redirectors used for links.
const LINK_TRACKERS: &[(&str, &str)] = &[
    ("list-manage.com", "/track/click"),
    ("mandrillapp.com", "/track/click"),
    ("sendgrid.net", "/ls/click"),
    ("ct.sendgrid.net", ""),
    ("mailchimp.com", "/track/click"),
    ("links.iterable.com", "/a/"),
    ("hubspotlinks.com", ""),
    ("hs-sites.com", "/e2t"),
    ("sidekickopen", ""),
    ("convertkit-mail.com", ""),
    ("click.mailgun", ""),
    ("cmail19.com", "/t/"),
    ("customeriomail.com", ""),
    ("mailtrack.io", ""),
];

fn host_matches(host: &str, pattern: &str) -> bool {
    if pattern.contains('.') {
        host == pattern || host.ends_with(&format!(".{pattern}"))
    } else {
        host.contains(pattern)
    }
}

fn listed(list: &[(&str, &str)], host: &str, path: &str) -> bool {
    let host = host.to_ascii_lowercase();
    list.iter()
        .any(|(h, p)| host_matches(&host, h) && path.starts_with(p))
}

/// Whether `host` and `path` belong to a known tracking pixel or analytics beacon.
pub fn is_tracker(host: &str, path: &str) -> bool {
    listed(PIXEL_TRACKERS, host, path)
}

/// Splits an `http(s)` URL into lower-cased host and path (with query). `None` for other URLs.
pub fn split_url(url: &str) -> Option<(String, String)> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("HTTPS://"))
        .or_else(|| url.strip_prefix("HTTP://"))?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let path = rest[end..].to_owned();
    Some((host, path))
}

/// Value of attribute `name` in the text of one tag (`img src="..." width="1"`).
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!(" {name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

fn is_tiny(tag: &str) -> bool {
    let small = |v: Option<&str>| {
        v.map(|v| v.trim().trim_end_matches("px"))
            .and_then(|v| v.parse::<f32>().ok())
            .is_some_and(|n| n <= 1.0)
    };
    if small(attr(tag, "width")) || small(attr(tag, "height")) {
        return true;
    }
    attr(tag, "style").is_some_and(|style| {
        style.split(';').any(|decl| {
            let Some((prop, value)) = decl.split_once(':') else {
                return false;
            };
            let (prop, value) = (
                prop.trim().to_ascii_lowercase(),
                value.trim().to_ascii_lowercase(),
            );
            match prop.as_str() {
                "display" => value == "none",
                "visibility" => value == "hidden",
                "width" | "height" | "max-width" | "max-height" => {
                    matches!(value.as_str(), "0" | "1" | "0px" | "1px")
                }
                _ => false,
            }
        })
    })
}

fn push(hits: &mut Vec<TrackerHit>, host: &str, kind: TrackerKind) {
    if hits.len() >= MAX_HITS || hits.iter().any(|h| h.host == host && h.kind == kind) {
        return;
    }
    hits.push(TrackerHit {
        host: host.to_owned(),
        kind,
    });
}

/// Finds trackers in the sanitized HTML of a message: images from known tracker hosts
/// (`pixel`), tiny or hidden images from any host (`beacon`) and links through known
/// click-tracking redirectors (`link`). Hits are deduplicated by host and kind, capped at
/// [`MAX_HITS`].
pub fn analyse(sanitized_html: &str) -> Vec<TrackerHit> {
    let mut hits = Vec::new();
    for part in sanitized_html.split('<').skip(1) {
        let Some((tag, _)) = part.split_once('>') else {
            continue;
        };
        let name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match name.as_str() {
            "img" => {
                let Some(src) = attr(tag, "data-mael-src").or_else(|| attr(tag, "src")) else {
                    continue;
                };
                let src = src.replace("&amp;", "&");
                let Some((host, path)) = split_url(&src) else {
                    continue;
                };
                if is_tracker(&host, &path) {
                    push(&mut hits, &host, TrackerKind::Pixel);
                } else if is_tiny(tag) {
                    push(&mut hits, &host, TrackerKind::Beacon);
                }
            }
            "a" => {
                let Some(href) = attr(tag, "href") else {
                    continue;
                };
                let href = href.replace("&amp;", "&");
                if let Some((host, path)) = split_url(&href) {
                    if listed(LINK_TRACKERS, &host, &path) {
                        push(&mut hits, &host, TrackerKind::Link);
                    }
                }
            }
            _ => {}
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_pixel_a_hidden_image_and_a_tracked_link() {
        let html = concat!(
            r#"<p>Hi</p><img data-mael-src="https://abc.list-manage.com/track/open.php?u=1&amp;id=2" width="1" height="1">"#,
            r#"<img data-mael-src="https://stats.unknown-shop.example/p.gif" width="1" height="1">"#,
            r#"<a href="https://click.list-manage.com/track/click?u=1">Shop</a>"#,
            r#"<a href="https://example.com/plain">plain</a><img data-mael-src="https://cdn.example.com/logo.png" width="200">"#,
        );
        let hits = analyse(html);
        assert_eq!(hits.len(), 3, "{hits:?}");
        assert!(hits
            .iter()
            .any(|h| h.kind == TrackerKind::Pixel && h.host == "abc.list-manage.com"));
        assert!(hits
            .iter()
            .any(|h| h.kind == TrackerKind::Beacon && h.host == "stats.unknown-shop.example"));
        assert!(hits
            .iter()
            .any(|h| h.kind == TrackerKind::Link && h.host == "click.list-manage.com"));
    }

    #[test]
    fn a_plain_message_has_no_hits() {
        assert!(analyse(r#"<p>Lunch?</p><a href="https://example.com/menu">menu</a><img data-mael-src="https://example.com/a.png" width="600" height="300">"#).is_empty());
    }

    #[test]
    fn hidden_by_style_counts_and_hits_are_deduplicated_and_capped() {
        let one = r#"<img data-mael-src="https://t.example.org/a.gif" style="display: none">"#;
        assert_eq!(analyse(&one.repeat(3)).len(), 1);
        let many: String = (0..40)
            .map(|i| format!(r#"<img data-mael-src="https://t{i}.example.org/a.gif" width="1">"#))
            .collect();
        assert_eq!(analyse(&many).len(), MAX_HITS);
    }

    #[test]
    fn hosts_only_never_urls() {
        let hits = analyse(r#"<a href="https://u1.ct.sendgrid.net/ls/click?upn=SECRET">x</a>"#);
        assert_eq!(hits[0].host, "u1.ct.sendgrid.net");
        assert!(!format!("{hits:?}").contains("SECRET"));
    }

    #[test]
    fn splits_urls() {
        assert_eq!(
            split_url("https://User@Host.Example:8080/a?b#c"),
            Some(("host.example".into(), "/a?b#c".into()))
        );
        assert_eq!(split_url("mailto:a@b.c"), None);
    }
}
