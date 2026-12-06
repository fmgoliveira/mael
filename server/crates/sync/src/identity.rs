//! Picking the address to reply from.
//!
//! A reply goes out from the address the mail was sent to, so people see the same address they
//! wrote to. The rules, in order:
//!
//! 1. The message was sent by one of your identities (replying to your own mail): that identity.
//! 2. One of your identities is among the recipients (To, then Cc), with `+tag` ignored.
//!    Identities of the message's own account win over other accounts' identities.
//! 3. The default identity of the message's account.
//! 4. Any identity of that account.

use mael_proto::Identity;

/// Lower-cases an address and drops a `+tag` from the local part.
pub fn canonical(addr: &str) -> String {
    let a = addr.trim().to_lowercase();
    match a.split_once('@') {
        Some((local, domain)) => {
            let local = local.split('+').next().unwrap_or(local);
            format!("{local}@{domain}")
        }
        None => a,
    }
}

fn find<'a>(
    identities: &'a [Identity],
    account_id: &str,
    addrs: &[String],
) -> Option<&'a Identity> {
    let wanted: Vec<String> = addrs.iter().map(|a| canonical(a)).collect();
    // Addresses are checked in order (To before Cc); the message's own account wins a tie.
    wanted.iter().find_map(|w| {
        identities
            .iter()
            .filter(|i| canonical(&i.email) == *w)
            .min_by_key(|i| i.account_id.as_str() != account_id)
    })
}

/// Chooses the identity to reply as. `account_id` is the account the message arrived in.
pub fn choose_reply_identity<'a>(
    identities: &'a [Identity],
    account_id: &str,
    from: &[String],
    to: &[String],
    cc: &[String],
) -> Option<&'a Identity> {
    if let Some(i) = find(identities, account_id, from) {
        return Some(i);
    }
    if let Some(i) = find(identities, account_id, to) {
        return Some(i);
    }
    if let Some(i) = find(identities, account_id, cc) {
        return Some(i);
    }
    let own = || {
        identities
            .iter()
            .filter(|i| i.account_id.as_str() == account_id)
    };
    own()
        .find(|i| i.is_default)
        .or_else(|| own().next())
        .or_else(|| identities.iter().find(|i| i.is_default))
        .or_else(|| identities.first())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mael_proto::{AccountId, IdentityId, IdentityKind};

    fn ident(id: &str, account: &str, email: &str, default: bool) -> Identity {
        Identity {
            id: IdentityId::new(id),
            account_id: AccountId::new(account),
            name: "Me".into(),
            email: email.into(),
            is_default: default,
            kind: IdentityKind::Primary,
            signature_new: None,
            signature_reply: None,
            hidden: false,
        }
    }

    fn set() -> Vec<Identity> {
        vec![
            ident("main", "a1", "me@example.com", true),
            ident("alias", "a1", "hello@example.com", false),
            ident("work", "a2", "me@work.test", true),
        ]
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn a_reply_uses_the_alias_the_mail_was_sent_to() {
        let ids = set();
        let c = choose_reply_identity(
            &ids,
            "a1",
            &s(&["bob@x.test"]),
            &s(&["Hello@Example.com"]),
            &[],
        );
        assert_eq!(c.unwrap().id.as_str(), "alias");
    }

    #[test]
    fn plus_tags_are_ignored() {
        let ids = set();
        let c = choose_reply_identity(
            &ids,
            "a1",
            &s(&["bob@x.test"]),
            &s(&["hello+shop@example.com"]),
            &[],
        );
        assert_eq!(c.unwrap().id.as_str(), "alias");
    }

    #[test]
    fn cc_counts_when_to_has_no_match_and_to_wins_over_cc() {
        let ids = set();
        let c = choose_reply_identity(
            &ids,
            "a1",
            &s(&["bob@x.test"]),
            &s(&["list@x.test"]),
            &s(&["hello@example.com"]),
        );
        assert_eq!(c.unwrap().id.as_str(), "alias");
        let c = choose_reply_identity(
            &ids,
            "a1",
            &s(&["bob@x.test"]),
            &s(&["me@example.com"]),
            &s(&["hello@example.com"]),
        );
        assert_eq!(c.unwrap().id.as_str(), "main");
    }

    #[test]
    fn replying_to_your_own_mail_keeps_the_sender_identity() {
        let ids = set();
        let c = choose_reply_identity(
            &ids,
            "a1",
            &s(&["hello@example.com"]),
            &s(&["bob@x.test"]),
            &[],
        );
        assert_eq!(c.unwrap().id.as_str(), "alias");
    }

    #[test]
    fn falls_back_to_the_accounts_default_then_any() {
        let ids = set();
        let c = choose_reply_identity(
            &ids,
            "a2",
            &s(&["bob@x.test"]),
            &s(&["bcc-list@x.test"]),
            &[],
        );
        assert_eq!(c.unwrap().id.as_str(), "work");
        let only_alias = vec![ident("x", "a1", "x@example.com", false)];
        let c = choose_reply_identity(&only_alias, "a1", &[], &[], &[]);
        assert_eq!(c.unwrap().id.as_str(), "x");
        assert!(choose_reply_identity(&[], "a1", &[], &[], &[]).is_none());
    }

    #[test]
    fn the_same_address_on_two_accounts_prefers_the_messages_account() {
        let ids = vec![
            ident("g", "a1", "me@example.com", true),
            ident("o", "a2", "me@example.com", true),
        ];
        let c = choose_reply_identity(
            &ids,
            "a2",
            &s(&["bob@x.test"]),
            &s(&["me@example.com"]),
            &[],
        );
        assert_eq!(c.unwrap().id.as_str(), "o");
    }
}
