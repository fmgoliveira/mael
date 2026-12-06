//! Mailbox roles and the "Done" (archive) semantics per provider.

use mael_proto::{MailboxRole, Provider};
use mael_store::mailboxes::MailboxRecord;

/// Decides a mailbox's role: the provider's hint (IMAP `SPECIAL-USE`) wins, then name heuristics
/// in several languages. The top-level `INBOX` is always the inbox.
pub fn infer_role(hint: Option<MailboxRole>, remote_id: &str, name: &str) -> MailboxRole {
    if let Some(h) = hint {
        return h;
    }
    if remote_id.eq_ignore_ascii_case("INBOX") {
        return MailboxRole::Inbox;
    }
    let n = name.trim().to_lowercase();
    let n = n.as_str();
    if n == "mael snoozed" || n == "mael/snoozed" {
        return MailboxRole::Snoozed;
    }
    let any = |names: &[&str]| names.contains(&n);
    if any(&[
        "inbox",
        "caixa de entrada",
        "posteingang",
        "boîte de réception",
        "bandeja de entrada",
        "postvak in",
    ]) {
        MailboxRole::Inbox
    } else if any(&[
        "sent",
        "sent items",
        "sent mail",
        "sent messages",
        "enviados",
        "itens enviados",
        "mensagens enviadas",
        "gesendet",
        "gesendete elemente",
        "gesendete objekte",
        "éléments envoyés",
        "envoyés",
        "elementos enviados",
        "verzonden",
    ]) {
        MailboxRole::Sent
    } else if any(&[
        "drafts",
        "draft",
        "rascunhos",
        "entwürfe",
        "brouillons",
        "borradores",
        "concepten",
    ]) {
        MailboxRole::Drafts
    } else if any(&[
        "trash",
        "deleted",
        "deleted items",
        "deleted messages",
        "bin",
        "lixeira",
        "itens excluídos",
        "itens eliminados",
        "papelera",
        "gelöschte elemente",
        "papierkorb",
        "corbeille",
        "éléments supprimés",
        "verwijderd",
    ]) {
        MailboxRole::Trash
    } else if any(&[
        "spam",
        "junk",
        "junk e-mail",
        "junk email",
        "bulk mail",
        "lixo eletrônico",
        "lixo electrónico",
        "correio não solicitado",
        "correo no deseado",
        "unerwünscht",
        "courrier indésirable",
    ]) {
        MailboxRole::Spam
    } else if any(&[
        "archive",
        "archives",
        "all mail",
        "arquivo",
        "arquivados",
        "archivo",
        "archiv",
        "archivo",
        "archivio",
    ]) {
        MailboxRole::Archive
    } else {
        MailboxRole::Custom
    }
}

/// What "Done" does for a thread (PLAN §4.1). Mael's Done/Not-done maps onto the provider's
/// archive concept so other mail apps see the same state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoneAction {
    /// Move the thread's messages out of the inbox into this mailbox (IMAP, Graph).
    MoveTo(String),
    /// Remove the inbox label and keep everything else (Gmail).
    RemoveInboxLabel(String),
    /// The account has no archive mailbox: Done cannot be applied at the provider.
    NoArchiveMailbox,
}

/// Picks the Done action for an account from its mailboxes.
pub fn done_action(provider: Provider, mailboxes: &[MailboxRecord]) -> DoneAction {
    let find = |role: MailboxRole| {
        mailboxes
            .iter()
            .find(|m| m.role == role)
            .map(|m| m.id.clone())
    };
    match provider {
        Provider::Gmail => find(MailboxRole::Inbox)
            .map_or(DoneAction::NoArchiveMailbox, DoneAction::RemoveInboxLabel),
        Provider::Graph | Provider::Imap => {
            find(MailboxRole::Archive).map_or(DoneAction::NoArchiveMailbox, DoneAction::MoveTo)
        }
    }
}

/// What "Not done" does: the inverse of [`done_action`], always a move back to the inbox for
/// move-based providers or re-adding the inbox label for Gmail.
pub fn undone_target(mailboxes: &[MailboxRecord]) -> Option<String> {
    mailboxes
        .iter()
        .find(|m| m.role == MailboxRole::Inbox)
        .map(|m| m.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mb(id: &str, role: MailboxRole) -> MailboxRecord {
        MailboxRecord {
            id: id.into(),
            user_id: "u".into(),
            account_id: "a".into(),
            name: id.into(),
            role,
            parent_id: None,
            remote_id: id.into(),
            cursor: None,
            unread_count: 0,
            total_count: 0,
        }
    }

    #[test]
    fn hint_beats_name_and_names_map_in_many_languages() {
        assert_eq!(
            infer_role(Some(MailboxRole::Archive), "Foo", "Whatever"),
            MailboxRole::Archive
        );
        assert_eq!(infer_role(None, "INBOX", "INBOX"), MailboxRole::Inbox);
        assert_eq!(infer_role(None, "INBOX/Sent", "Sent"), MailboxRole::Sent);
        let cases = [
            ("Sent Items", MailboxRole::Sent),
            ("Itens Enviados", MailboxRole::Sent),
            ("Gesendet", MailboxRole::Sent),
            ("Rascunhos", MailboxRole::Drafts),
            ("Entwürfe", MailboxRole::Drafts),
            ("Deleted Items", MailboxRole::Trash),
            ("Lixeira", MailboxRole::Trash),
            ("Papierkorb", MailboxRole::Trash),
            ("Junk E-mail", MailboxRole::Spam),
            ("Spam", MailboxRole::Spam),
            ("Arquivo", MailboxRole::Archive),
            ("Archive", MailboxRole::Archive),
            ("Receipts", MailboxRole::Custom),
        ];
        for (name, role) in cases {
            assert_eq!(infer_role(None, name, name), role, "{name}");
        }
        // Only the top-level INBOX counts by id; a nested "Inbox" folder is judged by its name.
        assert_eq!(
            infer_role(None, "Clients/INBOX", "Clients"),
            MailboxRole::Custom
        );
    }

    #[test]
    fn done_semantics_per_provider() {
        let boxes = vec![
            mb("in", MailboxRole::Inbox),
            mb("arch", MailboxRole::Archive),
            mb("trash", MailboxRole::Trash),
        ];
        assert_eq!(
            done_action(Provider::Imap, &boxes),
            DoneAction::MoveTo("arch".into())
        );
        assert_eq!(
            done_action(Provider::Graph, &boxes),
            DoneAction::MoveTo("arch".into())
        );
        assert_eq!(
            done_action(Provider::Gmail, &boxes),
            DoneAction::RemoveInboxLabel("in".into())
        );
        assert_eq!(
            done_action(Provider::Imap, &boxes[..1]),
            DoneAction::NoArchiveMailbox
        );
        assert_eq!(undone_target(&boxes).as_deref(), Some("in"));
        assert_eq!(undone_target(&boxes[1..]), None);
    }
}
