use super::*;
use controls::{Choice::*, DIAGNOSTICS, Page, Topic};
use dashboard::{Mode, Priority};
use windows_sys::Win32::Foundation::{
    APPMODEL_ERROR_NO_PACKAGE, ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS,
};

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

fn snapshot() -> Snapshot {
    Snapshot {
        system: Ok(machine("Professional")),
        reported_level: Ok(Some(1)),
        readings: vec![Ok(Reading::default()); CONTROLS.len()],
        outcome: None,
    }
}

fn priority(state: &Snapshot, id: usize) -> Priority {
    state
        .rows()
        .into_iter()
        .find(|row| row.id == id)
        .unwrap()
        .priority
}

#[test]
fn overview_separates_stored_level_from_policy_and_edition() {
    let mut state = snapshot();
    let level = id(DIAGNOSTICS);
    state.reported_level = Ok(Some(3));
    assert_eq!(priority(&state, level), Priority::Review);
    assert_eq!(state.highlight(Scope::Device, Topic::Level), "No policy");
    state.readings[level].as_mut().unwrap().value = Some(1);
    assert_eq!(priority(&state, level), Priority::Verify);
    assert!(state.reading_text(level).contains("Optional"));
    assert!(state.reading_text(level).contains("Required only"));
    state.reported_level = Ok(Some(0));
    state.readings[level].as_mut().unwrap().value = Some(0);
    assert!(!state.reading_text(level).contains("Off"));
    state.system = Ok(machine("Enterprise"));
    assert_eq!(state.diagnostic_level(), "Off");
    state.system = Err("Cannot verify edition".into());
    assert_eq!(priority(&state, level), Priority::Verify);
    assert!(!state.reading_text(level).contains("Off"));
    for value in [Ok(None), Err("Denied".into()), Ok(Some(37))] {
        state.reported_level = value;
        assert_eq!(priority(&state, level), Priority::Verify);
        assert!(!state.diagnostic_level().contains("Off"));
    }
}

#[test]
fn overview_prioritizes_enabled_preferences_without_claiming_samples_are_sent() {
    let mut state = snapshot();
    let offers = id("TailoredExperiencesWithDiagnosticDataEnabled");
    let samples = CONTROLS
        .iter()
        .position(|c| c.topic == Topic::Samples && c.scope == Scope::User)
        .unwrap();
    assert_eq!(priority(&state, offers), Priority::Verify);
    for index in [offers, samples] {
        state.readings[index].as_mut().unwrap().value = Some(1);
    }
    assert_eq!(state.rows()[0].id, offers);
    assert_eq!(priority(&state, offers), Priority::Review);
    assert_eq!(priority(&state, samples), Priority::Other);
    assert_eq!(state.highlight(Scope::User, Topic::Samples), "On");
    assert_eq!(state.highlight(Scope::Device, Topic::Samples), "No policy");
    state.reported_level = Ok(Some(3));
    assert_eq!(priority(&state, samples), Priority::Review);
    state.readings[id(DIAGNOSTICS)].as_mut().unwrap().value = Some(1);
    assert_eq!(priority(&state, samples), Priority::Verify);
    state.readings[offers].as_mut().unwrap().value = Some(0);
    assert_eq!(priority(&state, offers), Priority::Other);
    state.readings[offers].as_mut().unwrap().guarded = true;
    assert_eq!(priority(&state, offers), Priority::Verify);
    assert!(!state.highlight(Scope::User, Topic::Offers).contains("Off"));
    state.readings[samples].as_mut().unwrap().value = Some(8);
    assert_eq!(priority(&state, samples), Priority::Verify);
    assert_eq!(Tab::Inspect(samples).section(), Tab::Account);
    assert_eq!(
        Tab::Inspect(id("AllowLinguisticDataCollection")).section(),
        Tab::Diagnostics
    );
}

#[test]
fn overview_respects_read_only_and_device_only_boundaries_on_errors() {
    let flag = Some(OsStr::new("--device-review"));
    let store = Review::new(Access::SettingsOnly, true, flag);
    let portable = Review::new(Access::Portable, false, None);
    let mut state = snapshot();
    assert_eq!(store.home(), Tab::Overview);
    assert_eq!(
        Review::new(Access::Portable, true, flag).home(),
        Tab::Diagnostics
    );
    assert_eq!(state.mode(&store), Mode::SettingsOnly);
    let dumps = id("LimitDumpCollection");
    state.readings[dumps] = Err("Unreadable".into());
    assert_eq!(priority(&state, dumps), Priority::Verify);
    assert_ne!(state.value_label(dumps), "No policy");
    state.system.as_mut().unwrap().managed = true;
    assert_eq!(state.mode(&store), Mode::Managed);
    assert_eq!(state.mode(&portable), Mode::Managed);
    state.system = Err("Cannot check management".into());
    assert_eq!(state.mode(&portable), Mode::Unverified);
    assert_eq!(state.mode(&store), Mode::Unverified);
    assert!(matches!(store, Review::Checklist(checks) if checks.is_empty()));
}

#[test]
fn comparisons_keep_the_opening_baseline_and_track_reversions_on_refresh() {
    let mut dashboard = Dashboard::default();
    let mut second = snapshot();
    second.reported_level = Ok(Some(3));
    let ad_id = id("Enabled");
    second.readings[ad_id].as_mut().unwrap().value = Some(1);
    dashboard.compare(snapshot(), &second);
    assert_eq!(dashboard.since_opening.len(), 2);
    assert_eq!(dashboard.since_opening[0].id, Some(id(DIAGNOSTICS)));
    assert!(dashboard.since_opening[0].before.contains("Required only"));
    assert!(dashboard.since_opening[0].now.contains("Optional"));
    let mut third = snapshot();
    third.readings[ad_id].as_mut().unwrap().value = Some(1);
    dashboard.compare(second, &third);
    assert_eq!(dashboard.since_opening.len(), 1);
    assert_eq!(dashboard.since_opening[0].id, Some(ad_id));
    assert_eq!(dashboard.last_check.len(), 1);
    assert_eq!(dashboard.last_check[0].id, Some(id(DIAGNOSTICS)));
    dashboard.compare(third, &snapshot());
    assert!(dashboard.since_opening.is_empty());
    assert_eq!(dashboard.last_check[0].id, Some(ad_id));
}

#[test]
fn comparisons_show_policy_flags_and_availability_not_portable_bookkeeping() {
    let mut dashboard = Dashboard::default();
    let offers = id("TailoredExperiencesWithDiagnosticDataEnabled");
    let mut second = snapshot();
    second.readings[id("Enabled")].as_mut().unwrap().receipt = Some(0);
    second.readings[offers].as_mut().unwrap().guarded = true;
    second.readings[id("LimitDumpCollection")] = Err("Denied".into());
    second.system.as_mut().unwrap().managed = true;
    dashboard.compare(snapshot(), &second);
    assert_eq!(dashboard.last_check.len(), 3);
    assert_eq!(dashboard.last_check[0].id, None);
    assert!(dashboard.last_check[1].now.contains("Unavailable"));
    assert!(dashboard.last_check[2].now.contains("policy may override"));
    let mut third = snapshot();
    third.readings[id("LimitDumpCollection")] = Err("Still unreadable".into());
    dashboard.compare(second, &third);
    assert_eq!(dashboard.last_check.len(), 2);
    assert_eq!(dashboard.since_opening.len(), 1);
    dashboard.compare(third, &snapshot());
    assert!(dashboard.last_check[0].before.contains("Unavailable"));
    assert!(dashboard.since_opening.is_empty());
}

#[test]
fn only_explicit_no_package_allows_direct_controls_and_the_device_window() {
    let flag = Some(OsStr::new("--device-review"));
    for status in [
        ERROR_INSUFFICIENT_BUFFER,
        ERROR_SUCCESS,
        ERROR_ACCESS_DENIED,
    ] {
        let access = Access::from_package_status(status);
        assert!(access.require_portable().is_err());
        let review = Review::new(access, true, flag);
        assert!(!review.device_only());
        assert!(matches!(review, Review::Checklist(_)));
    }
    let portable = Access::from_package_status(APPMODEL_ERROR_NO_PACKAGE);
    assert!(portable.require_portable().is_ok());
    assert!(Review::new(portable, true, flag).device_only());
    assert!(matches!(
        Review::new(portable, false, None),
        Review::Changes(Changes {
            device_only: false,
            admin: false,
            ..
        })
    ));
}

#[test]
fn checklist_keeps_mixed_scopes_across_refresh_without_using_portable_records() {
    let diagnostic = id(DIAGNOSTICS);
    let offers = id("TailoredExperiencesWithDiagnosticDataEnabled");
    let mut state = Snapshot {
        system: Ok(machine("Education")),
        reported_level: Ok(Some(0)),
        readings: vec![Ok(Reading::default()); CONTROLS.len()],
        outcome: None,
    };
    let review = Review::Checklist([diagnostic, offers].into());
    let selected = |s: &Snapshot| {
        let mut filter = p::TextFilter::new("not in the checklist");
        (0..CONTROLS.len())
            .filter(|&id| review.includes(id, None, s, &mut filter))
            .collect::<Vec<_>>()
    };
    assert_eq!(state.diagnostic_level(), "Off");
    assert_eq!(selected(&state), [diagnostic, offers]);
    state.system = Err("Management status unavailable".into());
    state.readings[diagnostic] = Err("Not readable".into());
    state.readings[offers] = Ok(Reading {
        value: Some(1),
        receipt: Some(0),
        guarded: true,
    });
    assert_eq!(state.diagnostic_level(), "Check Settings");
    assert_eq!(selected(&state), [diagnostic, offers]);
    let mut filter = p::TextFilter::new("Tailored experiences");
    assert!(review.includes(offers, Some(Scope::User), &state, &mut filter));
    assert!(!review.includes(offers, Some(Scope::Device), &state, &mut filter));
    let portable = Review::Changes(Changes {
        changed_only: true,
        ..Default::default()
    });
    let mut all = p::TextFilter::new("");
    assert!(portable.includes(offers, Some(Scope::User), &state, &mut all));
    assert!(!portable.includes(id("Enabled"), Some(Scope::User), &state, &mut all));
    assert!(review.includes(id("Enabled"), Some(Scope::User), &state, &mut all));
}

#[test]
fn settings_routes_follow_windows_version_and_distinguish_sample_sharing_from_local_inking() {
    let mut sys = machine("Professional");
    sys.managed = true;
    let offers = &CONTROLS[id("TailoredExperiencesWithDiagnosticDataEnabled")].settings;
    assert_eq!(offers.destination(Some(&sys)).0, Page::General);
    sys.build = 19045;
    assert_eq!(offers.destination(Some(&sys)).0, Page::Feedback);
    let account = |path: &str| {
        CONTROLS
            .iter()
            .find(|c| c.path.ends_with(path))
            .unwrap()
            .settings
            .destination(Some(&sys))
            .0
    };
    assert_eq!(account("AdvertisingInfo"), Page::General);
    assert_eq!(account("TIPC"), Page::Feedback);
    assert_eq!(
        CONTROLS[id("LimitDumpCollection")]
            .settings
            .destination(None)
            .0,
        Page::Feedback
    );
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
