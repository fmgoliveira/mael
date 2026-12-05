//! Table-driven accuracy test over a labelled set of 100 messages.

use mael_proto::Category;
use mael_sync::categorize::{categorize, Context, Signals};

struct Row {
    label: Category,
    signals: Signals,
    ctx: Context,
}

fn category(s: &str) -> Category {
    match s {
        "people" => Category::People,
        "invitations" => Category::Invitations,
        "notifications" => Category::Notifications,
        "newsletters" => Category::Newsletters,
        other => panic!("unknown label {other}"),
    }
}

fn rows() -> Vec<Row> {
    include_str!("fixtures/categorize.txt")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split('|').collect();
            assert_eq!(f.len(), 4, "bad fixture line: {l}");
            let mut signals = Signals {
                from: f[1].to_owned(),
                subject: f[2].to_owned(),
                ..Signals::default()
            };
            let mut ctx = Context::default();
            for flag in f[3].split_whitespace() {
                match flag.split_once('=') {
                    None => match flag {
                        "lu" => signals.list_unsubscribe = true,
                        "lid" => signals.list_id = true,
                        "cal" => signals.calendar = true,
                        "wt" => ctx.written_to = true,
                        "self" => ctx.from_self = true,
                        other => panic!("unknown flag {other}"),
                    },
                    Some(("auto", v)) => signals.auto_submitted = Some(v.to_owned()),
                    Some(("prec", v)) => signals.precedence = Some(v.to_owned()),
                    Some((k, _)) => panic!("unknown flag {k}"),
                }
            }
            Row {
                label: category(f[0]),
                signals,
                ctx,
            }
        })
        .collect()
}

#[test]
fn the_fixture_set_has_100_messages_of_every_category() {
    let rows = rows();
    assert_eq!(rows.len(), 100);
    for c in [
        Category::People,
        Category::Invitations,
        Category::Notifications,
        Category::Newsletters,
    ] {
        assert!(rows.iter().filter(|r| r.label == c).count() >= 10, "{c:?}");
    }
}

#[test]
fn at_least_90_percent_of_the_labelled_messages_are_categorized_correctly() {
    let rows = rows();
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|r| {
            let got = categorize(&r.signals, &r.ctx);
            (got != r.label).then(|| {
                format!(
                    "{} / {:?}: expected {:?}, got {got:?}",
                    r.signals.from, r.signals.subject, r.label
                )
            })
        })
        .collect();
    let accuracy = 100 - wrong.len();
    assert!(
        accuracy >= 90,
        "accuracy {accuracy}% (< 90%); misses:\n{}",
        wrong.join("\n")
    );
    eprintln!("accuracy {accuracy}%; misses:\n{}", wrong.join("\n"));
}

#[test]
fn a_sender_override_wins_over_every_rule() {
    for r in rows() {
        for chosen in [
            Category::People,
            Category::Invitations,
            Category::Notifications,
            Category::Newsletters,
        ] {
            let ctx = Context {
                override_: Some(chosen),
                ..r.ctx
            };
            assert_eq!(categorize(&r.signals, &ctx), chosen, "{}", r.signals.from);
        }
    }
}

#[test]
fn rules_apply_in_order() {
    let base = Signals {
        from: "noreply@brand.example".into(),
        subject: "Hi".into(),
        list_unsubscribe: true,
        ..Signals::default()
    };
    let none = Context::default();
    assert_eq!(categorize(&base, &none), Category::Newsletters);
    // Calendar beats the list headers.
    let cal = Signals {
        calendar: true,
        ..base.clone()
    };
    assert_eq!(categorize(&cal, &none), Category::Invitations);
    // Someone the user has written to stays people, whatever the headers say.
    let wt = Context {
        written_to: true,
        ..none
    };
    assert_eq!(categorize(&base, &wt), Category::People);
    // Auto-Submitted demotes list mail to a notification.
    let auto = Signals {
        auto_submitted: Some("auto-generated".into()),
        ..base.clone()
    };
    assert_eq!(categorize(&auto, &none), Category::Notifications);
    // `Auto-Submitted: no` means a human.
    let human = Signals {
        from: "a@b.example".into(),
        list_unsubscribe: false,
        auto_submitted: Some("no".into()),
        ..base
    };
    assert_eq!(categorize(&human, &none), Category::People);
}
