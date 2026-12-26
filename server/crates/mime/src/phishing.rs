//! Phishing hints: warnings for mail that looks like it is not from who it claims.
//!
//! Pure functions over parsed headers. Hints are advice, never a reason to block or move mail.
//! Nothing here logs or stores addresses; callers keep the result as a short list of reasons.

use mael_proto::{Address, MessageWarning, WarningKind};

/// Result of one authentication check in an `Authentication-Results` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuthResult {
    /// The check passed.
    Pass,
    /// The check failed.
    Fail,
    /// The check failed softly (SPF `~all`).
    SoftFail,
    /// The check ran and had nothing to say (no record, neutral).
    None,
    /// The header is missing or does not mention this check.
    #[default]
    Unknown,
}

impl AuthResult {
    fn parse(v: &str) -> Self {
        match v.to_ascii_lowercase().as_str() {
            "pass" => Self::Pass,
            "fail" | "permerror" => Self::Fail,
            "softfail" => Self::SoftFail,
            "none" | "neutral" => Self::None,
            _ => Self::Unknown,
        }
    }

    fn failed(self) -> bool {
        matches!(self, Self::Fail | Self::SoftFail)
    }
}

/// SPF, DKIM and DMARC results of the receiving provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AuthResults {
    /// Sender Policy Framework.
    pub spf: AuthResult,
    /// DomainKeys Identified Mail.
    pub dkim: AuthResult,
    /// Domain-based Message Authentication.
    pub dmarc: AuthResult,
}

/// Reads the `Authentication-Results` header a provider added. Pass the value of the topmost one:
/// it is the one added last, by the provider that delivered the message to the mailbox; lower ones
/// come from earlier hops and can be forged. A missing header gives all `Unknown`.
pub fn parse_auth(header: Option<&str>) -> AuthResults {
    let mut out = AuthResults::default();
    let Some(header) = header else { return out };
    // `authserv-id; spf=pass smtp.mailfrom=...; dkim=pass ...; dmarc=pass ...`
    for clause in header.split(';').skip(1) {
        let clause = clause.trim();
        let Some((method, rest)) = clause.split_once('=') else {
            continue;
        };
        let result = AuthResult::parse(rest.split_whitespace().next().unwrap_or(""));
        let slot = match method.trim().to_ascii_lowercase().as_str() {
            "spf" => &mut out.spf,
            "dkim" => &mut out.dkim,
            "dmarc" => &mut out.dmarc,
            _ => continue,
        };
        // Several DKIM signatures: one good one is enough; otherwise keep the first answer.
        if *slot == AuthResult::Unknown || (*slot != AuthResult::Pass && result == AuthResult::Pass)
        {
            *slot = result;
        }
    }
    out
}

/// Common two-label public suffixes. Not the full public suffix list: a domain under a suffix
/// missing here is compared as if its last two labels were the registered domain.
const TWO_LABEL_SUFFIXES: &[&str] = &[
    "co.uk", "org.uk", "ac.uk", "gov.uk", "me.uk", "ltd.uk", "plc.uk", "com.br", "net.br",
    "org.br", "gov.br", "com.au", "net.au", "org.au", "edu.au", "gov.au", "co.nz", "org.nz",
    "co.jp", "or.jp", "ne.jp", "ac.jp", "co.kr", "or.kr", "co.in", "net.in", "org.in", "com.cn",
    "net.cn", "org.cn", "com.hk", "com.sg", "com.my", "com.mx", "com.ar", "com.co", "com.tr",
    "com.pt", "com.es", "co.za", "org.za", "co.il", "com.ua", "com.pl", "co.id", "com.ph",
    "com.vn", "com.tw", "com.eg", "com.ng", "co.ke",
];

/// The registered domain of a host: its public suffix plus one label (`mail.example.co.uk` gives
/// `example.co.uk`). Lower-cased, trailing dot removed.
pub fn registered_domain(host: &str) -> String {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').filter(|l| !l.is_empty()).collect();
    if labels.len() <= 2 {
        return labels.join(".");
    }
    let last_two = labels[labels.len() - 2..].join(".");
    let keep = if TWO_LABEL_SUFFIXES.contains(&last_two.as_str()) {
        3
    } else {
        2
    };
    labels[labels.len().saturating_sub(keep)..].join(".")
}

/// Domain part of an address, lower-cased.
fn domain_of(email: &str) -> Option<String> {
    let d = email.rsplit_once('@')?.1.trim();
    (!d.is_empty()).then(|| d.to_ascii_lowercase())
}

/// Edit distance between two short strings, stopping early above `max`.
pub fn levenshtein(a: &str, b: &str, max: usize) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        if cur.iter().all(|&v| v > max) {
            return max + 1;
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Decodes a Punycode label (RFC 3492, without the `xn--` prefix). `None` when malformed.
fn punycode_decode(input: &str) -> Option<String> {
    const BASE: u32 = 36;
    const TMIN: u32 = 1;
    const TMAX: u32 = 26;
    const SKEW: u32 = 38;
    const DAMP: u32 = 700;
    let (basic, extended) = match input.rfind('-') {
        Some(i) => (&input[..i], &input[i + 1..]),
        None => ("", input),
    };
    let mut out: Vec<char> = basic.chars().collect();
    let (mut n, mut i, mut bias) = (128u32, 0u32, 72u32);
    let digits: Vec<u32> = extended
        .chars()
        .map(|c| match c {
            'a'..='z' => Some(c as u32 - 'a' as u32),
            'A'..='Z' => Some(c as u32 - 'A' as u32),
            '0'..='9' => Some(c as u32 - '0' as u32 + 26),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let mut pos = 0;
    while pos < digits.len() {
        let old_i = i;
        let mut w = 1u32;
        let mut k = BASE;
        loop {
            let d = *digits.get(pos)?;
            pos += 1;
            i = i.checked_add(d.checked_mul(w)?)?;
            let t = if k <= bias {
                TMIN
            } else if k >= bias + TMAX {
                TMAX
            } else {
                k - bias
            };
            if d < t {
                break;
            }
            w = w.checked_mul(BASE - t)?;
            k += BASE;
        }
        let len = out.len() as u32 + 1;
        // Bias adaptation.
        let mut delta = if old_i == 0 {
            (i - old_i) / DAMP
        } else {
            (i - old_i) / 2
        };
        delta += delta / len;
        let mut kk = 0;
        while delta > ((BASE - TMIN) * TMAX) / 2 {
            delta /= BASE - TMIN;
            kk += BASE;
        }
        bias = kk + (BASE - TMIN + 1) * delta / (delta + SKEW);
        n = n.checked_add(i / len)?;
        i %= len;
        out.insert(i as usize, char::from_u32(n)?);
        i += 1;
    }
    Some(out.into_iter().collect())
}

/// Maps characters that look like Latin letters (Cyrillic and Greek lookalikes) to those letters.
fn skeleton_char(c: char) -> char {
    match c {
        'а' | 'α' | 'ａ' => 'a',
        'в' => 'b',
        'с' | 'ϲ' => 'c',
        'ԁ' => 'd',
        'е' | 'ε' | 'ё' => 'e',
        'ɡ' | 'ց' => 'g',
        'һ' => 'h',
        'і' | 'ι' | 'ı' | 'ӏ' => 'i',
        'ј' => 'j',
        'к' | 'κ' => 'k',
        'м' => 'm',
        'н' => 'h',
        'о' | 'ο' | 'օ' => 'o',
        'р' | 'ρ' => 'p',
        'ѕ' => 's',
        'т' | 'τ' => 't',
        'υ' | 'у' => 'y',
        'х' | 'χ' => 'x',
        _ => c,
    }
}

/// A domain as a human sees it: Punycode labels decoded, lookalike letters mapped to Latin.
/// `(skeleton, is_non_ascii)`.
fn skeleton(domain: &str) -> (String, bool) {
    let mut non_ascii = false;
    let labels: Vec<String> = domain
        .split('.')
        .map(|label| {
            let decoded = match label.strip_prefix("xn--").and_then(punycode_decode) {
                Some(d) => {
                    non_ascii = true;
                    d
                }
                None => label.to_owned(),
            };
            if !decoded.is_ascii() {
                non_ascii = true;
            }
            decoded.to_lowercase().chars().map(skeleton_char).collect()
        })
        .collect();
    (labels.join("."), non_ascii)
}

/// The part of a registered domain before its public suffix.
fn main_label(registered: &str) -> &str {
    registered.split('.').next().unwrap_or(registered)
}

/// A known domain this one imitates, if any. Exact matches never count.
fn lookalike_of<'a>(domain: &str, known: &'a [String]) -> Option<&'a str> {
    let (sk, non_ascii) = skeleton(domain);
    if known.iter().any(|k| k == domain) {
        return None;
    }
    for k in known {
        // Same site written with lookalike letters or Punycode.
        if non_ascii && sk == skeleton(k).0 {
            return Some(k);
        }
        // A typo: the part before the suffix is one or two edits away. Short names are too
        // easily one edit from an unrelated site, so they only count at distance one and from
        // five letters up.
        let (a, b) = (main_label(&sk), main_label(k));
        let longest = a.chars().count().max(b.chars().count());
        let max = if longest >= 8 { 2 } else { 1 };
        if a.chars().count().min(b.chars().count()) >= 5
            && a != b
            && levenshtein(a, b, max) <= max
            && sk.split_once('.').map(|x| x.1) == k.split_once('.').map(|x| x.1)
        {
            return Some(k);
        }
    }
    None
}

/// Common top-level domains that make a word with a dot look like a web address in a name.
const NAME_TLDS: &[&str] = &[
    "com", "net", "org", "io", "co", "app", "dev", "info", "biz", "us", "uk", "de", "fr", "pt",
    "br", "es", "it", "nl", "eu", "ca", "au",
];

/// An email address or web domain written inside a display name.
fn claimed_in_name(name: &str) -> Option<String> {
    for tok in name.split(|c: char| c.is_whitespace() || "<>()[]\"',;:".contains(c)) {
        let tok = tok.trim_matches(|c: char| !c.is_alphanumeric());
        if let Some((local, dom)) = tok.split_once('@') {
            if !local.is_empty() && dom.contains('.') {
                return Some(tok.to_ascii_lowercase());
            }
        }
        if let Some((host, tld)) = tok.rsplit_once('.') {
            if !host.is_empty()
                && NAME_TLDS.contains(&tld.to_ascii_lowercase().as_str())
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            {
                return Some(tok.to_ascii_lowercase());
            }
        }
    }
    None
}

/// What the hint checks look at.
#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    /// First `From` address.
    pub from: Option<&'a Address>,
    /// `Reply-To` addresses.
    pub reply_to: &'a [Address],
    /// The message carries a `List-Id` header (mailing lists rewrite From and Reply-To).
    pub is_list: bool,
    /// Authentication results of the receiving provider.
    pub auth: AuthResults,
}

/// Reasons to doubt a message, most serious first. `known_domains` are domains the user has
/// written to (lower-case host names). Messages without a sender or without authentication
/// results are not flagged for what cannot be known.
pub fn hints(input: &Input<'_>, known_domains: &[String]) -> Vec<MessageWarning> {
    let mut out = Vec::new();
    let Some(from) = input.from else { return out };
    let Some(from_host) = domain_of(&from.email) else {
        return out;
    };
    let from_reg = registered_domain(&from_host);

    let failed: Vec<&str> = [
        ("SPF", input.auth.spf),
        ("DKIM", input.auth.dkim),
        ("DMARC", input.auth.dmarc),
    ]
    .iter()
    .filter(|(_, r)| r.failed())
    .map(|(n, _)| *n)
    .collect();
    if !failed.is_empty() {
        out.push(MessageWarning {
            kind: WarningKind::AuthFailed,
            detail: Some(failed.join(", ")),
        });
    }

    if !input.is_list {
        let other = input
            .reply_to
            .iter()
            .filter_map(|a| domain_of(&a.email))
            .map(|h| registered_domain(&h))
            .find(|d| *d != from_reg);
        if let Some(d) = other {
            out.push(MessageWarning {
                kind: WarningKind::ReplyToMismatch,
                detail: Some(d),
            });
        }
    }

    let known: Vec<String> = known_domains.iter().map(|d| registered_domain(d)).collect();
    if let Some(k) = lookalike_of(&from_reg, &known) {
        out.push(MessageWarning {
            kind: WarningKind::LookalikeDomain,
            detail: Some(k.to_owned()),
        });
    }

    if let Some(claimed) = from.name.as_deref().and_then(claimed_in_name) {
        let differs = match claimed.split_once('@') {
            Some(_) => claimed != from.email.to_ascii_lowercase(),
            None => registered_domain(&claimed) != from_reg,
        };
        if differs {
            out.push(MessageWarning {
                kind: WarningKind::DisplayNameSpoof,
                detail: Some(claimed),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(name: Option<&str>, email: &str) -> Address {
        Address {
            name: name.map(Into::into),
            email: email.into(),
        }
    }

    fn kinds(i: &Input<'_>, known: &[&str]) -> Vec<WarningKind> {
        let known: Vec<String> = known.iter().map(|s| (*s).to_owned()).collect();
        hints(i, &known).into_iter().map(|w| w.kind).collect()
    }

    fn auth(spf: &str, dkim: &str, dmarc: &str) -> AuthResults {
        parse_auth(Some(&format!(
            "mx.example.net; spf={spf} smtp.mailfrom=a@b.c; dkim={dkim} header.d=b.c; dmarc={dmarc} header.from=b.c"
        )))
    }

    #[test]
    fn parses_authentication_results() {
        let a = auth("pass", "fail", "softfail");
        assert_eq!(
            (a.spf, a.dkim, a.dmarc),
            (AuthResult::Pass, AuthResult::Fail, AuthResult::SoftFail)
        );
        assert_eq!(parse_auth(None), AuthResults::default());
        // Several signatures: one pass wins.
        let m = parse_auth(Some("mx; dkim=fail header.d=a.b; dkim=pass header.d=c.d"));
        assert_eq!(m.dkim, AuthResult::Pass);
    }

    #[test]
    fn registered_domains() {
        for (host, want) in [
            ("mail.example.com", "example.com"),
            ("example.com", "example.com"),
            ("a.b.example.co.uk", "example.co.uk"),
            ("shop.loja.com.br", "loja.com.br"),
            ("Example.COM.", "example.com"),
        ] {
            assert_eq!(registered_domain(host), want, "{host}");
        }
    }

    #[test]
    fn table_of_messages() {
        let ana = addr(Some("Ana"), "ana@example.com");
        let clean = Input {
            from: Some(&ana),
            reply_to: &[],
            is_list: false,
            auth: auth("pass", "pass", "pass"),
        };
        assert!(kinds(&clean, &["paypal.com"]).is_empty());

        let dkim_fail = Input {
            auth: auth("pass", "fail", "pass"),
            ..clean
        };
        assert_eq!(kinds(&dkim_fail, &[]), [WarningKind::AuthFailed]);

        let other = [addr(None, "ana@elsewhere.net")];
        let mismatch = Input {
            reply_to: &other,
            ..clean
        };
        assert_eq!(kinds(&mismatch, &[]), [WarningKind::ReplyToMismatch]);
        let list = Input {
            is_list: true,
            ..mismatch
        };
        assert!(
            kinds(&list, &[]).is_empty(),
            "mailing lists rewrite Reply-To"
        );
        let same = [addr(None, "support@mail.example.com")];
        let same_domain = Input {
            reply_to: &same,
            ..clean
        };
        assert!(kinds(&same_domain, &[]).is_empty());
    }

    #[test]
    fn lookalike_domains() {
        let fake = addr(None, "service@paypa1.com");
        let i = Input {
            from: Some(&fake),
            reply_to: &[],
            is_list: false,
            auth: AuthResults::default(),
        };
        assert_eq!(kinds(&i, &["paypal.com"]), [WarningKind::LookalikeDomain]);
        // Exact match and unrelated domains are fine; so is a sender he has written to himself.
        let real = addr(None, "service@paypal.com");
        let r = Input {
            from: Some(&real),
            ..i
        };
        assert!(kinds(&r, &["paypal.com"]).is_empty());
        assert!(kinds(&i, &["paypal.com", "paypa1.com"]).is_empty());
        assert!(kinds(&i, &["example.org"]).is_empty());
        // Short names are not compared.
        let short = addr(None, "a@abc.com");
        let s = Input {
            from: Some(&short),
            ..i
        };
        assert!(kinds(&s, &["abd.com"]).is_empty());
        // Cyrillic letters inside an otherwise Latin name, and the same in Punycode.
        let cyr = addr(None, "a@pаypal.com");
        assert_eq!(
            kinds(
                &Input {
                    from: Some(&cyr),
                    ..i
                },
                &["paypal.com"]
            ),
            [WarningKind::LookalikeDomain]
        );
        let puny = addr(None, "a@xn--pypal-4ve.com");
        assert_eq!(
            kinds(
                &Input {
                    from: Some(&puny),
                    ..i
                },
                &["paypal.com"]
            ),
            [WarningKind::LookalikeDomain]
        );
    }

    #[test]
    fn display_names_that_claim_another_address() {
        let a = addr(Some("support@paypal.com"), "x@evil.example");
        let i = Input {
            from: Some(&a),
            reply_to: &[],
            is_list: false,
            auth: AuthResults::default(),
        };
        assert_eq!(kinds(&i, &[]), [WarningKind::DisplayNameSpoof]);
        let b = addr(Some("Amazon.com Support"), "x@gmail.com");
        assert_eq!(
            kinds(
                &Input {
                    from: Some(&b),
                    ..i
                },
                &[]
            ),
            [WarningKind::DisplayNameSpoof]
        );
        let ok = addr(Some("Amazon.com"), "orders@mail.amazon.com");
        assert!(kinds(
            &Input {
                from: Some(&ok),
                ..i
            },
            &[]
        )
        .is_empty());
        let plain = addr(Some("Ana Ribeiro"), "ana@example.com");
        assert!(kinds(
            &Input {
                from: Some(&plain),
                ..i
            },
            &[]
        )
        .is_empty());
    }

    #[test]
    fn missing_headers_never_warn() {
        let none = Input {
            from: None,
            reply_to: &[],
            is_list: false,
            auth: AuthResults::default(),
        };
        assert!(kinds(&none, &["paypal.com"]).is_empty());
    }

    #[test]
    fn levenshtein_distances() {
        assert_eq!(levenshtein("paypal", "paypa1", 2), 1);
        assert_eq!(levenshtein("paypal", "paypal", 2), 0);
        assert!(levenshtein("kitten", "sitting", 2) > 2);
    }
}
