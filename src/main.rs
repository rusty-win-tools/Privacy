#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controls;
#[cfg(test)]
mod tests;
mod views;
mod windows;

use controls::{CONTROLS, Edit, Reading, Scope, System};
use pulse_ui::{self as p, eframe, egui::*};
use std::{sync::Arc, thread};

enum Job {
    Scan,
    Apply {
        scope: Scope,
        sys: System,
        edits: Vec<Edit>,
    },
}

struct Snapshot {
    system: Result<System, String>,
    reported_level: Result<Option<u32>, String>,
    readings: Vec<Result<Reading, String>>,
    outcome: Option<Result<String, String>>,
}

impl Snapshot {
    fn collect(job: Job) -> Self {
        let result = match &job {
            Job::Scan => None,
            Job::Apply { scope, sys, edits } => Some(windows::apply(*scope, sys, edits)),
        };
        let system = windows::system().map_err(|e| format!("{e:#}"));
        let reported_level = windows::diagnostic_preference().map_err(|e| format!("{e:#}"));
        let readings: Vec<_> = CONTROLS
            .iter()
            .map(|c| windows::read(c, None).map_err(|e| format!("{e:#}")))
            .collect();
        let outcome = match (job, result) {
            (Job::Apply { edits, .. }, Some(Ok(()))) => {
                if edits
                    .iter()
                    .all(|e| readings[e.id].as_ref() == Ok(&e.after))
                {
                    Some(Ok("Changes saved and verified. Windows may require signing out or restarting to apply them.".into()))
                } else {
                    Some(Err("Windows committed the changes but a setting no longer matches. Check current values before proceeding.".into()))
                }
            }
            (_, Some(Err(e))) => Some(Err(format!("Could not apply changes: {e:#}"))),
            _ => None,
        };
        Self {
            system,
            reported_level,
            readings,
            outcome,
        }
    }
}

struct Privacy {
    shell: p::Shell,
    hwnd: isize,
    admin: bool,
    device_only: bool,
    tab: usize,
    state: Option<Snapshot>,
    worker: Option<Arc<p::Latest<Snapshot>>>,
    edits: Vec<Edit>,
    confirm: bool,
    filter: String,
    changed_only: bool,
}

impl Privacy {
    fn new(cc: &eframe::CreationContext<'_>, shell: p::Shell) -> Self {
        let mut app = Self {
            shell,
            hwnd: p::native::window(cc),
            admin: windows::admin(),
            device_only: std::env::args_os()
                .nth(1)
                .is_some_and(|arg| arg == "--device-review"),
            tab: 0,
            state: None,
            worker: None,
            edits: vec![],
            confirm: false,
            filter: String::new(),
            changed_only: false,
        };
        app.start(&cc.egui_ctx, Job::Scan);
        app
    }

    fn start(&mut self, ctx: &Context, job: Job) {
        if self.worker.is_some() {
            return;
        }
        let latest = p::Latest::new(ctx);
        let send = latest.clone();
        match thread::Builder::new()
            .name("Privacy settings".into())
            .spawn(move || send.post(Snapshot::collect(job)))
        {
            Ok(_) => {
                self.worker = Some(latest);
            }
            Err(e) => self
                .shell
                .notice(format!("Cannot start a settings check: {e}")),
        }
    }

    fn poll(&mut self) {
        if let Some(state) = self.worker.as_ref().and_then(|w| w.take()) {
            self.worker = None;
            if matches!(state.outcome, Some(Ok(_))) {
                self.tab = usize::from(
                    self.edits
                        .first()
                        .is_some_and(|e| CONTROLS[e.id].scope == Scope::User),
                );
                self.filter.clear();
                self.changed_only = false;
                self.edits.clear();
            } else {
                let count = self.edits.len();
                self.edits.retain(|edit| {
                    state.system.as_ref().is_ok_and(|sys| {
                        state.readings[edit.id]
                            .as_ref()
                            .is_ok_and(|v| edit.verify(sys, *v).is_ok())
                    })
                });
                if count != self.edits.len() {
                    self.shell
                        .notice("Settings changed outside Privacy. Outdated choices were cleared.");
                }
            }
            self.state = Some(state);
        }
    }
}

fn main() {
    p::run("Privacy", Privacy::new);
}
