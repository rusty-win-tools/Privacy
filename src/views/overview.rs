use super::*;
use crate::{
    controls::Topic,
    dashboard::{Difference, Filter, Mode, Priority},
};

impl Privacy {
    pub(super) fn overview(&mut self, ui: &mut Ui, state: &Snapshot) {
        let mode = state.mode(&self.review);
        if let Some(id) = self.dashboard.show(ui, self.shell.t, state, mode) {
            self.tab = Tab::Inspect(id);
        }
    }
}

impl Dashboard {
    fn show(&mut self, ui: &mut Ui, t: p::Palette, state: &Snapshot, mode: Mode) -> Option<usize> {
        let rows = state.rows();
        let count = |priority| rows.iter().filter(|r| r.priority == priority).count();
        let mut inspect = None;
        ScrollArea::vertical().id_salt(("overview", self.filter)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Privacy overview");
                match mode {
                    Mode::SettingsOnly => p::badge(ui, t, "Read-only • Use Windows Settings"),
                    Mode::Portable => p::badge(ui, t, "Portable • Review before applying"),
                    Mode::Managed => {
                        ui.colored_label(t.warning, "Managed PC • Read-only. Ask your organization about locked switches.");
                    }
                    Mode::Unverified => {
                        ui.colored_label(t.warning, "Read-only • Windows edition or management unknown. Refresh to retry.");
                    }
                }
            });
            highlights(ui, t, state);
            ui.horizontal_wrapped(|ui| {
                for (filter, title, n) in [
                    (Filter::All, "All", rows.len()),
                    (Filter::Review, "Review first", count(Priority::Review)),
                    (Filter::Verify, "Verify", count(Priority::Verify)),
                    (Filter::SinceOpening, "Since opening", self.since_opening.len()),
                    (Filter::LastCheck, "Last check", self.last_check.len()),
                ] {
                    ui.selectable_value(&mut self.filter, filter, format!("{title} ({n})"));
                }
            });
            let differences = match self.filter {
                Filter::SinceOpening => Some((&self.since_opening, "Opening")),
                Filter::LastCheck => Some((&self.last_check, "Previous")),
                _ => None,
            };
            if let Some((changes, before)) = differences {
                if !self.has_comparison() {
                    p::empty(ui, t, "\u{e895}", "Opening readings captured", "Press F5 after using Windows Settings. Comparisons stay in this window only.");
                } else {
                    ui.label("Compares completed checks in this window, including availability and policy flags. This isn't a log of who changed Windows.");
                    if changes.is_empty() {
                        ui.label("No differences between these readings.");
                    }
                    for change in changes {
                        if let Some(id) = difference(ui, t, change, before) {
                            inspect = Some(id);
                        }
                    }
                }
                return;
            }
            ui.label(p::small(t, "View opens a control without selecting a change. Press F5 to compare with the first and previous checks."));
            let mut group = None;
            for row in &rows {
                if (self.filter == Filter::Review && row.priority != Priority::Review)
                    || (self.filter == Filter::Verify && row.priority != Priority::Verify)
                {
                    continue;
                }
                if group != Some(row.priority) {
                    group = Some(row.priority);
                    ui.label(p::section(match row.priority {
                        Priority::Review => "Review first",
                        Priority::Verify => "Verify in Windows",
                        Priority::Other => "Other readings",
                    }));
                }
                ui.push_id(row.id, |ui| {
                    p::panel(ui, t, |ui| {
                        ui.spacing_mut().item_spacing.y = p::UNIT;
                        ui.horizontal_wrapped(|ui| {
                            if view_button(ui, t, row.id) {
                                inspect = Some(row.id);
                            }
                            if self.since_opening.iter().any(|d| d.id == Some(row.id)) {
                                ui.colored_label(t.accent, "Changed since opening");
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            p::badge(ui, t, &state.reading_text(row.id));
                            ui.label(row.note);
                        });
                        ui.collapsing("Why this matters", |ui| {
                            let c = &CONTROLS[row.id];
                            ui.label(c.detail);
                            let (page, hint) = c.settings.destination(state.system.as_ref().ok());
                            ui.label(p::small(t, format!("{}: {hint}", page.title())));
                        });
                    });
                });
            }
            if group.is_none() {
                ui.label("No readings in this group. Choose All to see every control.");
            }
        });
        inspect
    }
}

fn highlights(ui: &mut Ui, t: p::Palette, state: &Snapshot) {
    use Scope::{Device, User};
    use Topic::*;
    let groups = [
        (
            "Device diagnostics",
            [
                ("Stored", state.diagnostic_level()),
                ("Policy", state.highlight(Device, Level)),
            ],
        ),
        (
            "My account: ads & tips",
            [
                ("Offers", state.highlight(User, Offers)),
                ("Ad ID", state.highlight(User, AdvertisingId)),
            ],
        ),
        (
            "Inking & typing samples",
            [
                ("My account", state.highlight(User, Samples)),
                ("Device policy", state.highlight(Device, Samples)),
            ],
        ),
    ];
    p::panel(ui, t, |ui| {
        let group = |column: &mut Ui, (title, readings): (&str, [(&str, String); 2])| {
            column.spacing_mut().item_spacing.y = p::UNIT;
            column.label(p::section(title));
            for (label, value) in readings {
                column.horizontal_wrapped(|ui| {
                    ui.label(p::small(t, label));
                    ui.label(RichText::new(value).strong());
                });
            }
        };
        if ui.available_width() < 580. {
            for item in groups {
                ui.vertical(|ui| group(ui, item));
            }
        } else {
            ui.columns(groups.len(), |columns| {
                for (column, item) in columns.iter_mut().zip(groups) {
                    group(column, item);
                }
            });
        }
        ui.label(p::small(t, "Stored values, not measured uploads. No policy means Windows decides. Ads and tips don't set the diagnostic level. Sharing samples requires optional diagnostics."));
    });
}

fn view_button(ui: &mut Ui, t: p::Palette, id: usize) -> bool {
    let c = &CONTROLS[id];
    let clicked = ui.button(format!("View {}", c.title)).clicked();
    let scope = if c.scope == Scope::User {
        "My account"
    } else {
        "Device"
    };
    let area = match c.topic {
        Topic::Level | Topic::Logs | Topic::Dumps | Topic::DeviceName => "Diagnostics",
        Topic::Offers | Topic::AdvertisingId => "Personalization",
        Topic::Samples => "Sample sharing",
        Topic::Prompts => "Prompts only",
    };
    ui.label(p::small(t, format!("{scope} • {area}")));
    clicked
}

fn difference(ui: &mut Ui, t: p::Palette, change: &Difference, before: &str) -> Option<usize> {
    let mut inspect = None;
    p::panel(ui, t, |ui| {
        if let Some(id) = change.id {
            ui.horizontal_wrapped(|ui| {
                if view_button(ui, t, id) {
                    inspect = Some(id);
                }
            });
        } else {
            ui.label(p::section("Windows version and management"));
        }
        ui.label(format!("{before}: {}", change.before));
        ui.colored_label(t.accent, format!("Now: {}", change.now));
    });
    inspect
}
