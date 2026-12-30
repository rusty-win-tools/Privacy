use super::*;
use controls::{Choice::*, DIAGNOSTICS};

fn machine(edition: &str) -> System {
    System {
        edition: edition.into(),
        build: 26100,
        managed: false,
    }
}

fn id(name: &str) -> usize {
    CONTROLS.iter().position(|c| c.name == name).unwrap()
}

#[test]
fn diagnostic_limits_follow_edition_and_os_generation() {
    let diagnostics = id(DIAGNOSTICS);
    let initial = Reading::default();
    let pro = machine("Professional");
    let limit = Edit::plan(&pro, diagnostics, initial, Restrict).unwrap();
    assert_eq!(limit.after.value, Some(1));
    assert!(Edit::plan(&pro, diagnostics, initial, Off).is_err());
    assert!(Edit::plan(&machine("Core"), diagnostics, initial, Restrict).is_err());
    let enterprise = machine("Enterprise");
    let disabled = Edit::plan(&enterprise, diagnostics, initial, Off).unwrap();
    assert_eq!(disabled.after.value, Some(0));
    assert_eq!(
        Edit::plan(&enterprise, diagnostics, disabled.after, Restore)
            .unwrap()
            .after,
        initial
    );
    let ten = System {
        build: 19045,
        ..pro
    };
    assert!(Edit::plan(&ten, id("LimitDumpCollection"), initial, Restrict).is_err());
}

#[test]
fn restore_distinguishes_an_enabled_preference_from_an_absent_one() {
    let sys = machine("Core");
    for (id, c) in CONTROLS
        .iter()
        .enumerate()
        .filter(|(_, c)| c.scope == Scope::User)
    {
        for value in [None, Some(1)] {
            let old = Reading {
                value,
                ..Default::default()
            };
            let edit = Edit::plan(&sys, id, old, Restrict).unwrap();
            assert_eq!(edit.after.value, Some(0), "{}", c.title);
            assert_eq!(
                Edit::plan(&sys, id, edit.after, Restore).unwrap().after,
                old
            );
        }
    }
}

#[test]
fn never_overwrites_existing_policies_or_replays_a_stale_review() {
    let sys = machine("Professional");
    let zero = Reading::default();
    let index = id("LimitDiagnosticLogCollection");
    let edit = Edit::plan(&sys, index, zero, Restrict).unwrap();
    for stale in [
        Reading {
            value: Some(0),
            ..zero
        },
        Reading {
            guarded: true,
            ..zero
        },
        Reading {
            receipt: Some(88),
            ..zero
        },
    ] {
        assert!(Edit::plan(&sys, index, stale, Restrict).is_err());
        assert!(edit.verify(&sys, stale).is_err());
    }
    let managed = System {
        managed: true,
        ..sys
    };
    assert!(edit.verify(&managed, zero).is_err());
    assert!(Edit::plan(&managed, index, edit.after, Restore).is_err());
}

#[test]
fn externally_changed_values_can_only_lose_the_stale_record() {
    let sys = machine("Professional");
    let index = id("AllowLinguisticDataCollection");
    let applied = Edit::plan(&sys, index, Reading::default(), Restrict)
        .unwrap()
        .after;
    let changed = Reading {
        value: Some(1),
        ..applied
    };
    assert!(Edit::plan(&sys, index, changed, Restore).is_err());
    let forget = Edit::plan(&sys, index, changed, Forget).unwrap();
    assert_eq!(
        forget.after,
        Reading {
            value: Some(1),
            ..Default::default()
        }
    );
}

#[test]
fn independent_switches_round_trip_together() {
    let sys = machine("Education");
    let mut receipts = std::collections::BTreeMap::new();
    for (id, c) in CONTROLS.iter().enumerate() {
        let edit = Edit::plan(&sys, id, Reading::default(), Restrict).unwrap();
        receipts.insert((c.scope.hive(), c.receipt_name()), edit.after);
    }
    for (id, c) in CONTROLS.iter().enumerate() {
        let saved = receipts
            .remove(&(c.scope.hive(), c.receipt_name()))
            .unwrap();
        assert_eq!(
            Edit::plan(&sys, id, saved, Restore).unwrap().after,
            Reading::default()
        );
    }
}

#[test]
#[ignore = "read-only check of installed Windows management APIs and settings"]
fn native_inspection() -> anyhow::Result<()> {
    windows::system()?;
    for control in CONTROLS {
        windows::read(control, None)?;
    }
    Ok(())
}
