//! Modified UTF-7 (RFC 3501 §5.1.3) decoding of mailbox names, for display.

fn b64(c: u8) -> Option<u32> {
    match c {
        b'A'..=b'Z' => Some(u32::from(c - b'A')),
        b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
        b'+' => Some(62),
        b',' => Some(63),
        _ => None,
    }
}

fn decode_run(run: &str) -> Option<String> {
    let mut bits = 0u32;
    let mut nbits = 0u32;
    let mut bytes = Vec::new();
    for c in run.bytes() {
        bits = (bits << 6) | b64(c)?;
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            bytes.push((bits >> nbits) as u8);
            bits &= (1 << nbits) - 1;
        }
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|p| u16::from_be_bytes([p[0], p[1]]))
        .collect();
    Some(String::from_utf16_lossy(&units))
}

/// Decodes a mailbox name; input that is not valid modified UTF-7 is returned unchanged.
pub fn decode(name: &str) -> String {
    if !name.contains('&') {
        return name.to_owned();
    }
    let mut out = String::new();
    let mut rest = name;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let Some(end) = after.find('-') else {
            return name.to_owned();
        };
        if end == 0 {
            out.push('&');
        } else {
            match decode_run(&after[..end]) {
                Some(s) => out.push_str(&s),
                None => return name.to_owned(),
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn plain_names_are_untouched() {
        assert_eq!(decode("INBOX"), "INBOX");
        assert_eq!(decode("Work/Projects"), "Work/Projects");
    }

    #[test]
    fn ampersand_and_unicode() {
        assert_eq!(decode("Tom &- Jerry"), "Tom & Jerry");
        assert_eq!(decode("&AOk-t&AOk-"), "été");
        assert_eq!(decode("Envoy&AOk-s"), "Envoyés");
        assert_eq!(decode("&ZeVnLIqe-"), "日本語");
    }

    #[test]
    fn garbage_is_returned_as_is() {
        assert_eq!(decode("broken&AOk"), "broken&AOk");
        assert_eq!(decode("&!!!-"), "&!!!-");
    }
}
