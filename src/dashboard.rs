use crate::{CONTROLS, Review, Scope, Snapshot, System, controls::Topic};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    SettingsOnly,
    Portable,
    Managed,
    Unverified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Review,
    Verify,
    Other,
}

pub struct Row {
    pub id: usize,
    pub priority: Priority,
    pub note: &'static str,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Filter {
    #[default]
    All,
    Review,
    Verify,
    SinceOpening,
    LastCheck,
}

pub struct Difference {
    pub id: Option<usize>,
    pub before: String,
    pub now: String,
}

#[derive(Default)]
pub struct Dashboard {
    pub filter: Filter,
    opening: Option<Snapshot>,
    pub since_opening: Vec<Difference>,
    pub last_check: Vec<Difference>,
}

impl Dashboard {
    pub fn compare(&mut self, previous: Snapshot, now: &Snapshot) {
        self.last_check = differences(&previous, now);
        self.since_opening = differences(self.opening.get_or_insert(previous), now);
    }

    pub fn has_comparison(&self) -> bool {
        self.opening.is_some()
    }
}

fn control_id(scope: Scope, topic: Topic) -> usize {
    CONTROLS
        .iter()
        .position(|c| c.scope == scope && c.topic == topic)
        .expect("overview control")
}

impl Snapshot {
    pub fn mode(&self, review: &Review) -> Mode {
        match &self.system {
            Err(_) => Mode::Unverified,
            Ok(sys) if sys.managed => Mode::Managed,
            Ok(_) if matches!(review, Review::Checklist(_)) => Mode::SettingsOnly,
            Ok(_) => Mode::Portable,
        }
    }

    pub fn diagnostic_level(&self) -> String {
        match self.reported_level {
            Err(_) => "Unavailable".into(),
            Ok(None) => "Not reported".into(),
            Ok(Some(0)) if self.system.is_err() => "Check Settings".into(),
            Ok(Some(0)) if self.system.as_ref().is_ok_and(System::allows_off) => "Off".into(),
            Ok(Some(0)) => "Required only (0)".into(),
            Ok(Some(1)) => "Required only".into(),
            Ok(Some(2)) => "Enhanced (legacy)".into(),
            Ok(Some(3)) => "Optional".into(),
            Ok(Some(n)) => format!("Unknown ({n})"),
        }
    }

    pub fn value_label(&self, id: usize) -> String {
        let c = &CONTROLS[id];
        let Ok(reading) = self.readings[id] else {
            return "Unavailable".into();
        };
        if c.topic == Topic::Level && reading.value == Some(0) {
            return match &self.system {
                Err(_) => "0 (edition unknown)".into(),
                Ok(sys) if sys.allows_off() => "Off".into(),
                Ok(_) => "Required only (0)".into(),
            };
        }
        c.label(reading.value)
    }

    pub fn highlight(&self, scope: Scope, topic: Topic) -> String {
        let id = control_id(scope, topic);
        if self.readings[id].as_ref().is_ok_and(|r| r.guarded) {
            return "Check policy".into();
        }
        self.value_label(id)
    }

    pub fn reading_text(&self, id: usize) -> String {
        let c = &CONTROLS[id];
        let value = self.value_label(id);
        let mut text = match c.topic {
            Topic::Level => format!("Stored: {}  /  Policy: {value}", self.diagnostic_level()),
            _ if c.scope == Scope::User => format!("Preference: {value}"),
            _ => format!("Policy: {value}"),
        };
        if self.readings[id].as_ref().is_ok_and(|r| r.guarded) {
            text.push_str(" (policy may override)");
        }
        text
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows: Vec<_> = (0..CONTROLS.len())
            .map(|id| {
                let (priority, note) = self.assess(id);
                Row { id, priority, note }
            })
            .collect();
        // An enabled sample preference still depends on optional diagnostics.
        let samples = control_id(Scope::User, Topic::Samples);
        if rows[samples].priority == Priority::Review {
            rows[samples].priority = rows[control_id(Scope::Device, Topic::Level)].priority;
        }
        rows.sort_by_key(|row| row.priority);
        rows
    }

    fn assess(&self, id: usize) -> (Priority, &'static str) {
        use Priority::*;
        let c = &CONTROLS[id];
        let Ok(reading) = self.readings[id] else {
            return (
                Verify,
                "Couldn't read this value. Refresh or check Windows Settings.",
            );
        };
        if self.system.as_ref().is_ok_and(|s| s.build < c.minimum) {
            return (
                Other,
                "This control is not supported on this Windows build.",
            );
        }
        if reading.guarded {
            return (
                Verify,
                "A related policy was found. Confirm the effective switch in Settings.",
            );
        }
        let max = if c.topic == Topic::Level { 3 } else { 1 };
        if reading.value.is_some_and(|n| n > max) {
            return (
                Verify,
                "Windows returned an unrecognized value. Check Settings.",
            );
        }
        if c.topic == Topic::Level {
            return match self.reported_level {
                Ok(Some(2 | 3)) if reading.value.is_some_and(|n| n <= 1) => (
                    Verify,
                    "A lower policy limit may apply. Confirm the level in Diagnostics & feedback.",
                ),
                Ok(Some(3)) if reading.value == Some(2) => (
                    Verify,
                    "A legacy policy may limit optional data. Check Diagnostics & feedback.",
                ),
                Ok(Some(3)) => (
                    Review,
                    "Check Send optional diagnostic data to limit usage and error details.",
                ),
                Ok(Some(2)) => (
                    Verify,
                    "Enhanced is a legacy level. Check Diagnostics & feedback.",
                ),
                Ok(Some(0)) if self.system.is_err() => (
                    Verify,
                    "The meaning of level 0 depends on the Windows edition. Refresh to retry.",
                ),
                Ok(Some(0 | 1)) => (
                    Other,
                    "The stored level doesn't request optional data. Connected services are separate.",
                ),
                _ => (
                    Verify,
                    "The stored level is unclear. Check Send optional diagnostic data.",
                ),
            };
        }
        if c.scope == Scope::User {
            return match reading.value {
                None => (
                    Verify,
                    "No explicit preference here. Check the switch in Windows Settings.",
                ),
                Some(0) => (Other, "The stored preference is off for this account."),
                Some(_) if c.topic == Topic::Offers => (
                    Review,
                    "Review tips based on diagnostic data. This doesn't control collection.",
                ),
                Some(_) if c.topic == Topic::AdvertisingId => (
                    Review,
                    "Review whether apps can use your advertising ID for personalized ads.",
                ),
                Some(_) => (
                    Review,
                    "Sharing samples also requires optional diagnostics. Check both settings.",
                ),
            };
        }
        let priority = if reading.value.is_some_and(|value| value != c.target) {
            Verify
        } else {
            Other
        };
        let note = match c.topic {
            Topic::Logs => {
                "Check optional diagnostics for related uploads. Local logs are separate."
            }
            Topic::Dumps => "Limiting memory details doesn't stop all crash reporting.",
            Topic::DeviceName => {
                "Windows normally excludes the PC name. Other identifiers may still be sent."
            }
            Topic::Samples => {
                "This covers all accounts. Check your own Improve inking & typing switch, too."
            }
            Topic::Prompts => {
                "Check Feedback frequency for prompts. It doesn't affect diagnostic collection."
            }
            _ => c.detail,
        };
        (priority, note)
    }
}

fn differences(before: &Snapshot, now: &Snapshot) -> Vec<Difference> {
    let mut changes = Vec::new();
    if before.system.as_ref().ok() != now.system.as_ref().ok() {
        let context = |s: &Snapshot| match &s.system {
            Ok(sys) => {
                let status = if sys.managed {
                    "Managed"
                } else {
                    "No management detected"
                };
                format!("{}  /  Build {}  /  {status}", sys.edition, sys.build)
            }
            Err(_) => "Edition or management unavailable".into(),
        };
        changes.push(Difference {
            id: None,
            before: context(before),
            now: context(now),
        });
    }
    for (id, c) in CONTROLS.iter().enumerate() {
        // Compare Windows observations, not portable restore records or error wording.
        let observed = |s: &Snapshot| s.readings[id].as_ref().ok().map(|r| (r.value, r.guarded));
        if observed(before) != observed(now)
            || (c.topic == Topic::Level
                && before.reported_level.as_ref().ok() != now.reported_level.as_ref().ok())
        {
            changes.push(Difference {
                id: Some(id),
                before: before.reading_text(id),
                now: now.reading_text(id),
            });
        }
    }
    changes
}
