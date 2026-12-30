#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controls;
mod dashboard;
#[cfg(test)]
mod tests;
mod views;
mod windows;

use controls::{CONTROLS, Edit, Reading, Scope, System};
use dashboard::Dashboard;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tab {
    Overview,
    Diagnostics,
    Account,
    Review,
    Guide,
    Inspect(usize),
}

impl Tab {
    fn controls(scope: Scope) -> Self {
        match scope {
            Scope::Device => Self::Diagnostics,
            Scope::User => Self::Account,
        }
    }

    fn section(self) -> Self {
        match self {
            Self::Inspect(id) => Self::controls(CONTROLS[id].scope),
            other => other,
        }
    }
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

    fn home(&self) -> Tab {
        if self.device_only() {
            Tab::Diagnostics
        } else {
            Tab::Overview
        }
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
    tab: Tab,
    dashboard: Dashboard,
    state: Option<Snapshot>,
    worker: Option<Arc<p::Latest<Snapshot>>>,
    filter: String,
}

impl Privacy {
    fn new(cc: &eframe::CreationContext<'_>, shell: p::Shell, review: Review) -> Self {
        let mut app = Self {
            shell,
            hwnd: p::native::window(cc),
            tab: review.home(),
            review,
            dashboard: Dashboard::default(),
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
                    if let Some(edit) = changes.edits.first() {
                        self.tab = Tab::controls(CONTROLS[edit.id].scope);
                    }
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
            if !self.review.device_only()
                && let Some(previous) = self.state.take()
            {
                self.dashboard.compare(previous, &state);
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
