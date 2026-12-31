use anyhow::{Context, Result, ensure};
use rusty_privacy_engine::{
    Access, Review, STORED, Snapshot,
    controls::{CONTROLS, Choice, DIAGNOSTICS, Edit, Page, Reading, Scope, System, Topic},
    dashboard::{Dashboard, Difference, Mode, Priority},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Refresh,
    Mark { id: usize, selected: bool },
    Clear,
    Choose { checks: u64, id: usize, key: String },
    Unstage { id: Option<usize> },
    Prepare,
    Withdraw,
    Apply { ticket: u64, confirmed: bool },
}

#[derive(Default)]
pub struct Engine {
    current: Option<Snapshot>,
    dashboard: Dashboard,
    checklist: BTreeSet<usize>,
    pending: BTreeMap<usize, Edit>,
    approval: Option<u64>,
    ticket: u64,
    checks: u64,
}

fn action(choice: Choice) -> &'static str {
    match choice {
        Choice::Restrict => "restrict",
        Choice::Off => "off",
        Choice::Restore => "restore",
        Choice::Forget => "forget",
    }
}

fn route(page: Page) -> &'static str {
    match page {
        Page::Feedback => "feedback",
        Page::General => "general",
        Page::Inking => "inking",
        Page::Speech => "speech",
        Page::Activity => "activity",
    }
}

fn setting(state: &Snapshot, id: usize) -> Result<(&System, Reading)> {
    let control = CONTROLS
        .get(id)
        .context("Choose a known privacy control.")?;
    ensure!(
        state.access.allows(control.scope),
        "Use the appropriate window for this setting."
    );
    let system = state
        .system
        .as_ref()
        .ok()
        .context("Windows management status is unknown.")?;
    let before = state.readings[id]
        .as_ref()
        .ok()
        .context("This reading is unavailable.")?;
    Ok((system, *before))
}

fn describe(edit: &Edit) -> Value {
    let control = &CONTROLS[edit.id];
    let label = |n: Option<u32>| {
        let stored = n.map_or("absent".to_owned(), |n| format!("DWORD {n}"));
        format!("{} ({stored})", control.label(n))
    };
    let note = match edit.choice {
        Choice::Forget => {
            "Only remove the obsolete restore record. The Windows setting stays unchanged."
        }
        Choice::Off => "Connected services and applications can still communicate.",
        Choice::Restore => {
            "Restores the earlier value or removes the override. More data may be shared."
        }
        Choice::Restrict => control.detail,
    };
    json!({"id":edit.id,"action":control.button(edit.choice),"before":label(edit.before.value),
        "after":label(edit.after.value),"note":note,"forget":edit.choice==Choice::Forget})
}

#[cfg(not(test))]
fn commit(expected: &System, edits: &[Edit]) -> (Result<()>, Snapshot) {
    let result = rusty_privacy_engine::apply(expected, edits);
    (result, Snapshot::collect())
}

#[cfg(test)]
fn commit(_: &System, _: &[Edit]) -> (Result<()>, Snapshot) {
    panic!("Native changes are disabled in tests.")
}

fn differences(values: &[Difference]) -> Vec<Value> {
    values
        .iter()
        .map(|d| {
            json!({
                "title":d.id.map_or("Windows edition and management",|id|CONTROLS[id].title),
                "id":d.id, "before":d.before, "now":d.now
            })
        })
        .collect()
}

impl Engine {
    fn update(&mut self, next: Snapshot) {
        self.approval = None;
        self.pending.retain(|&id, edit| {
            setting(&next, id).is_ok_and(|(system, current)| edit.verify(system, current).is_ok())
        });
        if let Some(previous) = self.current.take() {
            self.dashboard.compare(previous, &next);
        }
        self.current = Some(next);
        self.checks += 1;
    }

    fn choose(&mut self, checks: u64, id: usize, key: &str) -> Result<()> {
        ensure!(
            self.checks == checks,
            "The settings changed. Review them again."
        );
        let state = self.current.as_ref().context("Refresh first.")?;
        let (sys, before) = setting(state, id)?;
        let choice = CONTROLS[id]
            .choices(sys, before)?
            .iter()
            .copied()
            .find(|choice| action(*choice) == key)
            .context("That action is not available.")?;
        let edit = Edit::plan(sys, id, before, choice)?;
        if self.pending.get(&id) == Some(&edit) {
            self.pending.remove(&id);
        } else {
            self.pending.insert(id, edit);
        }
        Ok(())
    }

    fn apply_with(
        &mut self,
        ticket: u64,
        confirmed: bool,
        write: impl FnOnce(&System, &[Edit]) -> (Result<()>, Snapshot),
    ) -> Result<Value> {
        ensure!(
            self.approval.take() == Some(ticket) && confirmed && !self.pending.is_empty(),
            "Review the current changes and confirm before applying."
        );
        let state = self.current.as_ref().context("Refresh first.")?;
        let sys = state
            .system
            .as_ref()
            .ok()
            .context("Management status unavailable.")?;
        let edits: Vec<_> = self.pending.values().copied().collect();
        for edit in &edits {
            let (_, current) = setting(state, edit.id)?;
            edit.verify(sys, current)?;
        }
        let (result, after) = write(sys, &edits);
        let verified = result.is_ok()
            && edits
                .iter()
                .all(|e| after.readings[e.id].as_ref() == Ok(&e.after));
        let outcome = match result {
            Err(e) => format!("Could not apply changes: {e:#}"),
            Ok(_) => {
                self.pending.clear();
                if verified {
                    "Changes saved and verified. You may need to sign out or restart.".into()
                } else {
                    "Windows committed the changes but a value no longer matches. Check the latest readings before proceeding.".into()
                }
            }
        };
        self.update(after);
        let mut data = self.render()?;
        data["outcome"] = json!(outcome);
        data["verified"] = json!(verified);
        Ok(data)
    }

    fn render(&self) -> Result<Value> {
        let state = self
            .current
            .as_ref()
            .context("Check Windows settings first.")?;
        let checks = &self.checklist;
        let system = state.system.as_ref().ok();
        let device = state.access == Access::Device;
        let portable = state.access != Access::SettingsOnly;
        let review = if portable {
            Review::Portable
        } else {
            Review::Checklist(())
        };
        let mode = match state.mode(&review) {
            Mode::Managed => "Managed PC. Ask your organization about locked or missing controls.",
            Mode::Unverified => {
                "Unable to verify Windows edition or management. Check Windows Settings."
            }
            Mode::Portable if device => {
                "Administrator review. Device controls affect every account. Account edits are disabled here."
            }
            Mode::Portable => {
                "Account controls available. Device changes require separate administrator review."
            }
            Mode::SettingsOnly => {
                "Read-only. Use the checklist and open Windows Settings to make changes."
            }
        };
        let mut can_elevate = false;
        let mut rows = Vec::with_capacity(CONTROLS.len());
        for row in state.rows() {
            let id = row.id;
            let control = &CONTROLS[id];
            if device && control.scope != Scope::Device {
                continue;
            }
            let (page, hint) = control.settings.destination(system);
            let priority = match row.priority {
                Priority::Review => "Review first",
                Priority::Verify => "Verify",
                Priority::Other => "Other",
            };
            let value = state.readings[id].as_ref().ok();
            let mut options = vec![];
            let mut reason = None;
            if let (true, Some(sys), Some(reading)) = (portable, system, value) {
                match control.choices(sys, *reading) {
                    Err(e) => reason = Some(e.to_string()),
                    Ok(choices) if state.access.allows(control.scope) => {
                        for &choice in choices {
                            options.push(json!({"key":action(choice),"label":control.button(choice),
                                "active":self.pending.get(&id).is_some_and(|e|e.choice == choice)}));
                        }
                    }
                    Ok(_) => {
                        can_elevate = true;
                        reason = Some("Available in a separate administrator window.".to_owned());
                    }
                }
            }
            rows.push(json!({
                "id":id, "title":control.title, "priority":priority,
                "scope":if control.scope==Scope::Device {"Device"} else {"My account"},
                "readingText":state.reading_text(id), "note":row.note, "detail":control.detail,
                "selected":checks.contains(&id), "page":page.title(), "route":route(page), "hint":hint,
                "recorded":value.is_some_and(|r|r.receipt.is_some()),"options":options,"reason":reason,
                "path":format!("{}\\{}\\{}",control.scope.hive(),control.path,control.name),
                "raw":value.and_then(|r|r.value),
                "error":state.readings[id].as_ref().err(),
                "storedPath":(control.topic==Topic::Level).then(||format!("HKLM\\{STORED}\\{DIAGNOSTICS}")),
            }));
        }
        Ok(json!({
            "checks":self.checks,"selected":checks.len(),"rows":rows,
            "portable":portable,"device":device,"canElevate":can_elevate,
            "pending":self.pending.values().map(describe).collect::<Vec<_>>(),"ticket":self.approval,
            "mode":mode,"system":system.map(|s|format!("{}  ·  Build {}",s.edition,s.build)),
            "systemError":state.system.as_ref().err(),
            "storedValue":state.reported_level.as_ref().ok(),
            "storedError":state.reported_level.as_ref().err(),
            "reported":state.diagnostic_level(),"policy":state.highlight(Scope::Device,Topic::Level),
            "samples":state.highlight(Scope::User,Topic::Samples),
            "samplePolicy":state.highlight(Scope::Device,Topic::Samples),
            "offers":state.highlight(Scope::User,Topic::Offers),"ad":state.highlight(Scope::User,Topic::AdvertisingId),
            "baseline":differences(&self.dashboard.since_opening),"last":differences(&self.dashboard.last_check)
        }))
    }

    pub fn handle(&mut self, request: &Value) -> Result<Value> {
        let command: Request = serde_json::from_value(request.clone())?;
        if let Request::Apply { ticket, confirmed } = command {
            return self.apply_with(ticket, confirmed, commit);
        }
        self.approval = None;
        match command {
            Request::Refresh => self.update(Snapshot::collect()),
            Request::Mark { id, selected } => {
                ensure!(
                    id < CONTROLS.len()
                        && self
                            .current
                            .as_ref()
                            .is_some_and(|s| s.access != Access::Device
                                || CONTROLS[id].scope == Scope::Device),
                    "Choose a current reading."
                );
                if selected {
                    self.checklist.insert(id);
                } else {
                    self.checklist.remove(&id);
                }
            }
            Request::Clear => self.checklist.clear(),
            Request::Choose { checks, id, key } => self.choose(checks, id, &key)?,
            Request::Unstage { id: Some(id) } => {
                self.pending.remove(&id);
            }
            Request::Unstage { id: None } => self.pending.clear(),
            Request::Prepare => {
                ensure!(
                    !self.pending.is_empty(),
                    "Select at least one change first."
                );
                self.ticket += 1;
                self.approval = Some(self.ticket);
            }
            Request::Withdraw => {}
            Request::Apply { .. } => unreachable!(),
        }
        self.render()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(level: u32) -> Snapshot {
        Snapshot {
            access: Access::SettingsOnly,
            system: Ok(System {
                edition: "Professional".into(),
                build: 26100,
                managed: false,
            }),
            reported_level: Ok(Some(level)),
            readings: vec![Ok(Reading::default()); CONTROLS.len()],
        }
    }

    #[test]
    fn conflicting_readings_and_reversions_remain_distinct_from_checklist_changes() {
        let mut engine = Engine::default();
        engine.update(snapshot(1));
        let id = CONTROLS
            .iter()
            .position(|c| c.topic == Topic::Level)
            .unwrap();
        engine
            .handle(&json!({"op":"mark","id":id,"selected":true}))
            .unwrap();
        let mut next = snapshot(3);
        next.readings[id].as_mut().unwrap().value = Some(1);
        engine.update(next);
        let data = engine.render().unwrap();
        assert_eq!(data["baseline"].as_array().unwrap().len(), 1);
        let row = data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .unwrap();
        assert_eq!(row["priority"], "Verify");
        assert_eq!(row["selected"], true);
        engine.update(snapshot(1));
        let data = engine.handle(&json!({"op":"clear"})).unwrap();
        assert_eq!(data["baseline"], json!([]));
        assert_eq!(data["last"][0]["id"], id);
    }

    #[test]
    fn missing_policy_does_not_mean_off_and_overrides_are_visible() {
        let mut state = snapshot(0);
        let id = CONTROLS
            .iter()
            .position(|c| c.topic == Topic::Offers)
            .unwrap();
        state.readings[id] = Ok(Reading {
            value: Some(0),
            guarded: true,
            receipt: None,
        });
        let mut engine = Engine::default();
        engine.update(state);
        let data = engine.render().unwrap();
        assert_eq!(data["reported"], "Required only (0)");
        assert_eq!(data["policy"], "No policy");
        assert_eq!(data["offers"], "Check policy");
        assert!(
            engine
                .handle(&json!({"op":"mark","id":999,"selected":true}))
                .is_err()
        );
        assert!(engine.handle(&json!({"op":"apply"})).is_err());
    }

    fn prepare(engine: &mut Engine) -> u64 {
        engine.handle(&json!({"op":"prepare"})).unwrap()["ticket"]
            .as_u64()
            .unwrap()
    }

    #[test]
    fn reviewed_account_edits_are_one_use_and_recheck_both_value_and_restore_record() {
        let mut engine = Engine::default();
        let id = CONTROLS
            .iter()
            .position(|c| c.topic == Topic::AdvertisingId)
            .unwrap();
        let mut input = snapshot(1);
        input.access = Access::Account;
        input.readings[id].as_mut().unwrap().value = Some(1);
        engine.update(input);
        let choose = json!({"op":"choose","checks":1,"id":id,"key":"restrict"});
        let draft = engine.handle(&choose).unwrap();
        assert_eq!(draft["pending"][0]["after"], "Off (DWORD 0)");
        assert_eq!(draft["selected"], 0);
        let ticket = prepare(&mut engine);
        let denied = json!({"op":"apply","confirmed":false,"ticket":ticket});
        assert!(engine.handle(&denied).is_err());
        assert!(engine.apply_with(ticket, true, commit).is_err());
        let ticket = prepare(&mut engine);
        let data = engine
            .apply_with(ticket, true, |_, edits| {
                let mut after = snapshot(1);
                after.access = Access::Account;
                after.readings[id] = Ok(edits[0].after);
                (Ok(()), after)
            })
            .unwrap();
        assert_eq!(data["verified"], true);
        assert_eq!(data["pending"], json!([]));
        assert_eq!(data["last"][0]["id"], id);
        assert!(engine.apply_with(ticket, true, commit).is_err());
        assert!(engine.handle(&choose).is_err());
        engine
            .handle(&json!({"op":"choose","checks":2,"id":id,"key":"restore"}))
            .unwrap();
        let ticket = prepare(&mut engine);
        let data = engine
            .apply_with(ticket, true, |_, edits| {
                let mut after = snapshot(1);
                after.access = Access::Account;
                after.readings[id] = Ok(Reading {
                    receipt: Some(0),
                    ..edits[0].after
                });
                (Ok(()), after)
            })
            .unwrap();
        assert_eq!(data["verified"], false);
        assert_eq!(data["baseline"], json!([]));
        let forgotten = engine
            .handle(&json!({"op":"choose","checks":3,"id":id,"key":"forget"}))
            .unwrap();
        assert_eq!(forgotten["pending"][0]["forget"], true);
        assert_eq!(
            forgotten["pending"][0]["before"],
            forgotten["pending"][0]["after"]
        );
    }

    #[test]
    fn packaged_access_keeps_checklist_and_device_choices_require_separate_eligible_session() {
        let mut engine = Engine::default();
        let id = CONTROLS
            .iter()
            .position(|c| c.topic == Topic::Level)
            .unwrap();
        let user = CONTROLS
            .iter()
            .position(|c| c.scope == Scope::User)
            .unwrap();
        engine.update(snapshot(3));
        assert!(engine.choose(1, user, "restrict").is_err());
        assert!(engine.choose(1, id, "restrict").is_err());
        assert_eq!(engine.render().unwrap()["canElevate"], false);
        let mut device = snapshot(3);
        device.access = Access::Device;
        engine.update(device);
        assert!(engine.choose(2, user, "restrict").is_err());
        assert!(engine.choose(2, id, "off").is_err());
        engine.choose(2, id, "restrict").unwrap();
        let ticket = prepare(&mut engine);
        let mut managed = snapshot(3);
        managed.access = Access::Device;
        managed.system.as_mut().unwrap().managed = true;
        engine.update(managed);
        assert!(engine.pending.is_empty());
        assert!(engine.apply_with(ticket, true, commit).is_err());
        let mut enterprise = snapshot(3);
        enterprise.access = Access::Device;
        enterprise.system.as_mut().unwrap().edition = "Enterprise".into();
        engine.update(enterprise);
        engine.choose(4, id, "off").unwrap();
        assert_eq!(engine.pending[&id].after.value, Some(0));
        let ticket = prepare(&mut engine);
        engine.handle(&json!({"op":"withdraw"})).unwrap();
        assert!(engine.apply_with(ticket, true, commit).is_err());
    }
}
