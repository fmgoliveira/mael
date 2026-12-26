//! One-time codes: finds the login or verification code in a notification mail.
//!
//! Pure and conservative: a code must sit close to a keyword such as "verification code", and
//! things that only look like codes (years, amounts, order and phone numbers, promo codes, postal
//! codes) are rejected. When in doubt there is no code. Codes are never logged.

/// Words that announce a code; a code must be within [`WINDOW`] characters of one.
const KEYWORDS: &[&str] = &[
    "verification",
    "verify",
    "one-time",
    "one time",
    "otp",
    "passcode",
    "security code",
    "confirmation code",
    "login code",
    "sign-in code",
    "launch code",
    "code",
    "pin",
    "código",
    "codigo",
    "verificação",
    "verificacao",
    "senha",
];

/// Keywords strong enough to accept letters-and-digits codes (not just digits).
const STRONG: &[&str] = &[
    "verification",
    "one-time",
    "one time",
    "otp",
    "passcode",
    "security code",
    "confirmation code",
    "login code",
    "sign-in code",
    "launch code",
    "verificação",
    "verificacao",
];

/// Words before "code" that make it something else (postal, promo, tracking codes).
const NOT_A_LOGIN_CODE: &[&str] = &[
    "zip",
    "postal",
    "post",
    "area",
    "country",
    "promo",
    "promotion",
    "promotional",
    "discount",
    "coupon",
    "voucher",
    "referral",
    "tracking",
    "source",
    "error",
    "status",
    "response",
    "dial",
    "bar",
    "qr",
    "color",
    "colour",
    "dress",
    "postcode",
    "cep",
];

/// Words that mark a number as an order, invoice or reference.
const REFERENCE_WORDS: &[&str] = &[
    "order",
    "pedido",
    "invoice",
    "fatura",
    "ref",
    "reference",
    "referência",
    "ticket",
    "case",
    "tracking",
    "account",
    "conta",
    "nif",
    "iban",
    "total",
    "amount",
    "valor",
];

/// Words near a token that make it a promo code.
const PROMO_WORDS: &[&str] = &[
    "off", "discount", "promo", "coupon", "save", "desconto", "cupão",
];

/// How far (in characters) a code may be from its keyword.
const WINDOW: usize = 40;

/// Longest text looked at.
const MAX_TEXT: usize = 4000;

struct Token {
    start: usize,
    end: usize,
    /// The code as written, hyphens kept for letters-and-digits codes.
    text: String,
    digits_only: bool,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

fn tokens(chars: &[char]) -> Vec<Token> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !(chars[i].is_ascii_alphanumeric()) {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len()
            && (chars[i].is_ascii_alphanumeric()
                || (chars[i] == '-'
                    && i + 1 < chars.len()
                    && chars[i + 1].is_ascii_alphanumeric()
                    && i > start))
        {
            i += 1;
        }
        // Letters directly against the run (accents, other scripts) make it a word, not a code.
        let glued = (start > 0 && is_word_char(chars[start - 1]) && !chars[start - 1].is_ascii())
            || (i < chars.len() && is_word_char(chars[i]) && !chars[i].is_ascii());
        let raw: String = chars[start..i].iter().collect();
        let plain: String = raw.chars().filter(|c| *c != '-').collect();
        if glued || plain.is_empty() {
            continue;
        }
        let digits_only = plain.chars().all(|c| c.is_ascii_digit());
        out.push(Token {
            start,
            end: i,
            text: if digits_only { plain } else { raw },
            digits_only,
        });
    }
    // "123 456": two groups of three digits written with a space are one six-digit code.
    let mut merged: Vec<Token> = Vec::new();
    for t in out {
        if let Some(prev) = merged.last_mut() {
            let gap = &chars[prev.end..t.start];
            if prev.digits_only
                && t.digits_only
                && prev.text.len() == 3
                && t.text.len() == 3
                && gap == [' ']
            {
                prev.text.push_str(&t.text);
                prev.end = t.end;
                continue;
            }
        }
        merged.push(t);
    }
    merged
}

fn plausible_shape(t: &Token) -> bool {
    let plain: String = t.text.chars().filter(|c| *c != '-').collect();
    if t.digits_only {
        let n = plain.len();
        if !(4..=8).contains(&n) {
            return false;
        }
        // A year.
        if n == 4 {
            if let Ok(y) = plain.parse::<u32>() {
                if (1900..=2100).contains(&y) {
                    return false;
                }
            }
        }
        true
    } else {
        let n = plain.chars().count();
        (6..=8).contains(&n)
            && plain
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            && plain.chars().any(|c| c.is_ascii_digit())
            && plain.chars().any(|c| c.is_ascii_uppercase())
    }
}

fn word_before(chars: &[char], at: usize) -> String {
    let mut i = at;
    while i > 0 && chars[i - 1].is_whitespace() {
        i -= 1;
    }
    let end = i;
    while i > 0 && is_word_char(chars[i - 1]) {
        i -= 1;
    }
    chars[i..end].iter().collect()
}

fn rejected_by_context(chars: &[char], t: &Token) -> bool {
    // Currency, hash, plus and brackets directly before; percent, decimal parts and clock times after.
    let mut b = t.start;
    while b > 0 && chars[b - 1] == ' ' {
        b -= 1;
    }
    if b > 0 && matches!(chars[b - 1], '#' | '$' | '€' | '£' | '+' | '(' | '/' | '@') {
        return true;
    }
    if t.start > 0
        && matches!(chars[t.start - 1], '.' | ',')
        && t.start > 1
        && chars[t.start - 2].is_ascii_digit()
    {
        return true;
    }
    // Part of a longer number written in groups (a phone number).
    if b > 0 && chars[b - 1].is_ascii_digit() && b < t.start {
        return true;
    }
    if chars.get(t.end) == Some(&' ') && chars.get(t.end + 1).is_some_and(|c| c.is_ascii_digit()) {
        return true;
    }
    if let Some(&n) = chars.get(t.end) {
        if matches!(n, '%' | ':' | '@') {
            return true;
        }
        if matches!(n, '.' | ',') && chars.get(t.end + 1).is_some_and(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    // "order 123456", "order number 123456": the word before, or the one before that.
    let prev = word_before(chars, t.start).to_lowercase();
    if REFERENCE_WORDS.contains(&prev.as_str()) {
        return true;
    }
    let mut p = t.start;
    while p > 0 && chars[p - 1].is_whitespace() {
        p -= 1;
    }
    while p > 0 && is_word_char(chars[p - 1]) {
        p -= 1;
    }
    let before = word_before(chars, p).to_lowercase();
    matches!(prev.as_str(), "number" | "no" | "nr" | "número" | "id")
        && REFERENCE_WORDS.contains(&before.as_str())
}

/// Finds the one-time code in a message, from its subject and plain text. `None` when there is
/// none, or none sits close enough to a keyword.
pub fn extract_code(subject: &str, text: &str) -> Option<String> {
    let body: String = text.chars().take(MAX_TEXT).collect();
    let all = format!("{subject}\n{body}");
    let chars: Vec<char> = all.chars().collect();
    let lower: Vec<char> = all.to_lowercase().chars().collect();
    // Lower-casing can change the length (rare); then positions would drift, so give up.
    if lower.len() != chars.len() {
        return None;
    }
    let lower_str: String = lower.iter().collect();

    // Keyword spans (start, end, strong).
    let mut spans: Vec<(usize, usize, bool)> = Vec::new();
    for kw in KEYWORDS {
        let kw_chars: Vec<char> = kw.chars().collect();
        let mut from = 0;
        while from + kw_chars.len() <= lower.len() {
            if lower[from..from + kw_chars.len()] == kw_chars[..] {
                let before_ok = from == 0 || !is_word_char(lower[from - 1]);
                let after = from + kw_chars.len();
                let after_ok = after >= lower.len() || !is_word_char(lower[after]);
                let weak_context =
                    *kw == "code" && NOT_A_LOGIN_CODE.contains(&word_before(&lower, from).as_str());
                if before_ok && after_ok && !weak_context {
                    let strong = STRONG.contains(kw);
                    // "verify" and "pin" and the like count as codes' neighbours, not as strong.
                    spans.push((from, after, strong));
                }
            }
            from += 1;
        }
    }
    if spans.is_empty() {
        return None;
    }

    let mut best: Option<(usize, String)> = None;
    for t in tokens(&chars) {
        if !plausible_shape(&t) || rejected_by_context(&chars, &t) {
            continue;
        }
        let distance = spans
            .iter()
            .filter(|(_, _, strong)| t.digits_only || *strong)
            .filter_map(|&(s, e, _)| {
                let d = if t.start >= e {
                    t.start - e
                } else if s >= t.end {
                    s - t.end
                } else {
                    return None;
                };
                (d <= WINDOW).then_some(d)
            })
            .min();
        let Some(d) = distance else { continue };
        // A promo code sits next to words like "off" or "save".
        let lo = t.start.saturating_sub(WINDOW);
        let hi = (t.end + WINDOW).min(lower.len());
        let around: String = lower[lo..hi].iter().collect();
        if around
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| PROMO_WORDS.contains(&w))
        {
            continue;
        }
        if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, t.text));
        }
    }
    let _ = lower_str;
    best.map(|(_, c)| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Anonymised copies of the wording real services use.
    const POSITIVE: &[(&str, &str, &str)] = &[
        (
            "Your GitHub launch code",
            "Here's your GitHub launch code, ana!\n\n482913\n\nDon't share this code with anyone.",
            "482913",
        ),
        (
            "Google verification code",
            "Your Google verification code is 482913. If you didn't request it, ignore this mail.",
            "482913",
        ),
        (
            "Microsoft account security code",
            "Security code: 719203\n\nPlease use it to verify this sign-in.",
            "719203",
        ),
        (
            "Your bank",
            "Your one-time passcode is 591846. It expires in 10 minutes. Never share it.",
            "591846",
        ),
        (
            "Código de verificação",
            "O seu código de verificação é 482913. Não o partilhe com ninguém.",
            "482913",
        ),
        (
            "Código de segurança",
            "Código de segurança: 123456",
            "123456",
        ),
        (
            "Confirmar pagamento",
            "Utilize a senha 654321 para confirmar a operação.",
            "654321",
        ),
        ("Card PIN", "Your PIN is 4821 for the new card.", "4821"),
        (
            "Confirm your email",
            "Your confirmation code: A1B2C3 (valid for 15 minutes)",
            "A1B2C3",
        ),
        (
            "Sign in",
            "123 456 is your verification code for the app.",
            "123456",
        ),
        (
            "Verify",
            "Use the OTP ABC-123 to finish signing in.",
            "ABC-123",
        ),
    ];

    const NEGATIVE: &[(&str, &str)] = &[
        (
            "Order shipped",
            "Your order #482913 has shipped. Verification pending.",
        ),
        (
            "Receipt",
            "Order number 123456 verification of payment complete.",
        ),
        ("Call us", "Call +351 912 345 678 to get your code."),
        ("Invoice", "Invoice total $1234 code applied"),
        (
            "Happy 2024",
            "Verification of the 2024 results is complete.",
        ),
        ("Reminder", "Your code expires in 10 minutes."),
        (
            "Meeting",
            "Join at 10:30 for the code review with the team.",
        ),
        ("Sale", "Use code SAVE20 for 20% off your next order."),
        ("Delivery", "Zip code 90210 is not supported for delivery."),
        (
            "Tracking",
            "Tracking code 1Z999AA10123456784 shipped today.",
        ),
        (
            "Newsletter",
            "Our newsletter has no numbers close to the interesting words.",
        ),
        (
            "Amount",
            "Verification fee: 12.5000 charged to your account.",
        ),
    ];

    #[test]
    fn real_world_formats_extract() {
        for (subject, text, want) in POSITIVE {
            assert_eq!(
                extract_code(subject, text).as_deref(),
                Some(*want),
                "{subject}"
            );
        }
    }

    #[test]
    fn lookalikes_do_not() {
        for (subject, text) in NEGATIVE {
            assert_eq!(extract_code(subject, text), None, "{subject}");
        }
    }

    #[test]
    fn the_code_nearest_the_keyword_wins() {
        let text = "Reference 98765432 was created.\n\n\n\n\n\n\n\n\n\n\n\n\n\n\nYour verification code is 112233.";
        assert_eq!(extract_code("", text).as_deref(), Some("112233"));
    }
}
