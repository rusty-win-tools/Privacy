#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controls;
#[cfg(test)]
mod tests;
mod views;
mod windows;

use controls::{CONTROLS, Edit, Reading, Scope, System};
use pulse_ui::{self as p, eframe, egui::*};
use std::{collections::BTreeSet, ffi::OsStr, sync::Arc, thread};
use windows::Access;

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
    fn diagnostic_level(&self) -> &'static str {
        match self.reported_level {
            Ok(Some(0)) if self.system.is_err() => "Check Settings",
            Ok(Some(0)) if self.system.as_ref().is_ok_and(System::allows_off) => "Off",
            Ok(Some(0 | 1)) => "Required only",
            Ok(Some(2)) => "Enhanced (legacy)",
            Ok(Some(3)) => "Optional",
            _ => "Check Settings",
        }
    }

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

#[derive(Default)]
struct Changes {
    admin: bool,
    device_only: bool,
    edits: Vec<Edit>,
    confirm: bool,
    changed_only: bool,
}

enum Review {
    Checklist(BTreeSet<usize>),
    Changes(Changes),
}

impl Review {
    fn new(access: Access, admin: bool, arg: Option<&OsStr>) -> Self {
        match access {
            Access::SettingsOnly => Self::Checklist(BTreeSet::new()),
            Access::Portable => Self::Changes(Changes {
                admin,
                device_only: arg == Some(OsStr::new("--device-review")),
                ..Default::default()
            }),
        }
    }

    fn device_only(&self) -> bool {
        matches!(self, Self::Changes(c) if c.device_only)
    }

    fn includes(
        &self,
        id: usize,
        scope: Option<Scope>,
        state: &Snapshot,
        filter: &mut p::TextFilter,
    ) -> bool {
        let Some(scope) = scope else {
            return matches!(self, Self::Checklist(checks) if checks.contains(&id));
        };
        let c = &CONTROLS[id];
        if c.scope != scope {
            return false;
        }
        let detail = match self {
            Self::Checklist(_) => c.settings.destination(state.system.as_ref().ok()).1,
            Self::Changes(changes) => {
                if changes.changed_only
                    && !state.readings[id]
                        .as_ref()
                        .is_ok_and(|r| r.receipt.is_some())
                {
                    return false;
                }
                c.detail
            }
        };
        [c.title, detail, c.name].iter().any(|s| filter.matches(s))
    }
}

struct Privacy {
    shell: p::Shell,
    hwnd: isize,
    review: Review,
    tab: usize,
    state: Option<Snapshot>,
    worker: Option<Arc<p::Latest<Snapshot>>>,
    filter: String,
}

impl Privacy {
    fn new(cc: &eframe::CreationContext<'_>, shell: p::Shell, review: Review) -> Self {
        let mut app = Self {
            shell,
            hwnd: p::native::window(cc),
            review,
            tab: 0,
            state: None,
            worker: None,
            filter: String::new(),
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
            if let Review::Changes(changes) = &mut self.review {
                if matches!(state.outcome, Some(Ok(_))) {
                    self.tab = usize::from(
                        changes
                            .edits
                            .first()
                            .is_some_and(|e| CONTROLS[e.id].scope == Scope::User),
                    );
                    self.filter.clear();
                    changes.changed_only = false;
                    changes.edits.clear();
                } else {
                    let count = changes.edits.len();
                    changes.edits.retain(|edit| {
                        state.system.as_ref().is_ok_and(|sys| {
                            state.readings[edit.id]
                                .as_ref()
                                .is_ok_and(|v| edit.verify(sys, *v).is_ok())
                        })
                    });
                    if count != changes.edits.len() {
                        self.shell.notice(
                            "Settings changed outside Privacy. Outdated choices were cleared.",
                        );
                    }
                }
            }
            self.state = Some(state);
        }
    }
}

fn main() {
    let access = windows::access();
    let review = Review::new(
        access,
        access == Access::Portable && windows::admin(),
        std::env::args_os().nth(1).as_deref(),
    );
    p::run("Privacy", review.device_only(), move |cc, shell| {
        Privacy::new(cc, shell, review)
    });
}
