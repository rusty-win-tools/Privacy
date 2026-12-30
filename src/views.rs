use super::*;
use crate::controls::{Choice, Page};

mod overview;

const PAGES: [(Tab, &str, &str); 5] = [
    (Tab::Overview, "\u{e80f}", "Overview"),
    (Tab::Diagnostics, "\u{e72e}", "Diagnostics"),
    (Tab::Account, "\u{e77b}", "My account"),
    (Tab::Review, "\u{e9d5}", "Review"),
    (Tab::Guide, "\u{e713}", "Windows Settings"),
];
const DEVICE_PAGES: [(Tab, &str, &str); 2] = [PAGES[1], PAGES[3]];

impl Privacy {
    fn navigate<const N: usize>(&mut self, ctx: &Context, pages: [(Tab, &str, &str); N]) {
        let old = pages
            .iter()
            .position(|item| item.0 == self.tab.section())
            .unwrap_or_default();
        let mut index = old;
        let items = pages.map(|(_, icon, title)| (icon, title));
        self.shell
            .nav(ctx, &mut index, &items, "F5   Refresh settings");
        if old != index {
            self.tab = pages[index].0;
            self.filter.clear();
            if let Review::Changes(changes) = &mut self.review {
                changes.changed_only = false;
            }
        }
    }
}

impl eframe::App for Privacy {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.poll();
        let (count, confirm) = match &self.review {
            Review::Checklist(checks) => (checks.len(), false),
            Review::Changes(changes) => (changes.edits.len(), changes.confirm),
        };
        let ready = self.worker.is_none() && !confirm;
        if ready && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
            self.start(ctx, Job::Scan);
        }
        if self.worker.is_some()
            && matches!(&self.review, Review::Changes(changes) if !changes.edits.is_empty())
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if self.review.device_only() {
            self.navigate(ctx, DEVICE_PAGES);
        } else {
            self.navigate(ctx, PAGES);
        }
        let t = self.shell.t;
        TopBottomPanel::bottom("review")
            .show_separator_line(false)
            .frame(
                Frame::NONE
                    .fill(t.panel)
                    .inner_margin(Margin::symmetric(18, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.worker.is_some() {
                        ui.spinner();
                        ui.label("Checking settings...");
                    } else if let Some(sys) = self
                        .state
                        .as_ref()
                        .and_then(|state| state.system.as_ref().ok())
                    {
                        let scope = match &self.review {
                            _ if sys.managed => "Managed / read-only",
                            Review::Checklist(_) => "Read-only",
                            Review::Changes(changes) if changes.admin => "Administrator",
                            Review::Changes(_) => "Standard account",
                        };
                        ui.label(p::small(
                            t,
                            format!("{}  /  Build {}  /  {scope}", sys.edition, sys.build),
                        ));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.tab != Tab::Review
                            && count != 0
                            && p::primary(ui, t, &format!("Review ({count})")).clicked()
                        {
                            self.tab = Tab::Review;
                        }
                        if ui.add_enabled(ready, Button::new("Refresh")).clicked() {
                            self.start(ctx, Job::Scan);
                        }
                    });
                });
            });
        p::body(t).show(ctx, |ui| {
            let Some(s) = self.state.take() else {
                ui.label("Reading Windows privacy settings. Nothing is changed on startup.");
                if self.worker.is_none() && ui.button("Try again").clicked() {
                    self.start(ctx, Job::Scan);
                }
                return;
            };
            ui.add_enabled_ui(self.worker.is_none() && !confirm, |ui| {
                if matches!(self.review, Review::Changes(_))
                    && let Some(result) = &s.outcome
                {
                    match result {
                        Ok(msg) => ui.colored_label(t.accent, msg),
                        Err(msg) => ui.colored_label(t.danger, msg),
                    };
                }
                if self.tab == Tab::Overview {
                    self.overview(ui, &s);
                    return;
                }
                match &s.system {
                    Ok(sys) if sys.managed && matches!(self.review, Review::Checklist(_)) => {
                        ui.colored_label(t.warning, "This PC is managed. Ask your organization about switches that are locked or missing.");
                    }
                    Err(error) => {
                        ui.colored_label(t.warning, format!("Read-only. Could not verify the Windows edition or management status: {error}"));
                        ui.label("Refresh to retry or use Windows Settings.");
                    }
                    _ => {}
                }
                if self.tab == Tab::Guide {
                    self.guide(ui);
                } else if self.tab == Tab::Review && let Review::Changes(changes) = &mut self.review {
                    changes.review(ui, t, &mut self.tab);
                } else {
                    self.list(ui, &s);
                }
            });
            if let Review::Changes(changes) = &mut self.review
                && changes.confirm
                && let Ok(sys) = &s.system
                && let Some(job) = changes.confirmation(ctx, sys, t)
            {
                self.start(ctx, job);
            }
            self.state = Some(s);
        });
        self.shell.finish(ctx);
    }
}

impl Changes {
    fn review(&mut self, ui: &mut Ui, t: p::Palette, tab: &mut Tab) {
        p::header(ui, "Review changes", |ui| {
            if !self.edits.is_empty() {
                if p::primary(ui, t, "Continue").clicked() {
                    self.confirm = true;
                }
                if ui.button("Clear pending").clicked() {
                    self.edits.clear();
                }
            }
        });
        let mut remove = None;
        let Some(first) = self.edits.first() else {
            p::empty(
                ui,
                t,
                "\u{e9d5}",
                "No pending changes",
                "Select a setting first. To restore a previous choice, return to its section and turn on My changes.",
            );
            if ui.button("See diagnostics").clicked() {
                *tab = Tab::Diagnostics;
            }
            return;
        };
        ui.label(if CONTROLS[first.id].scope==Scope::Device{
            "All accounts on this PC. Device policies can lock related switches in Settings until restored."
        }else{
            "Current account only. Restore returns the original preference or removes an override that Privacy created."
        });
        ScrollArea::vertical().id_salt("pending").show(ui,|ui|{
            for (i,edit) in self.edits.iter().enumerate(){
                let c=&CONTROLS[edit.id];
                ui.push_id(i,|ui|p::panel(ui,t,|ui|{
                    ui.horizontal_wrapped(|ui|{
                        ui.label(p::section(c.title));
                        p::badge(ui,t,c.button(edit.choice));
                        if ui.button("Remove from review").clicked(){remove=Some(i);}
                    });
                    if edit.choice==Choice::Forget{
                        ui.label("Only forget the stale restore record. No Windows value will change.");
                    }else{
                        ui.horizontal_wrapped(|ui|{
                            ui.label(format!("Before: {}",c.label(edit.before.value)));
                            ui.separator();
                            ui.colored_label(t.accent,format!("After: {}",c.label(edit.after.value)));
                        });
                        if edit.choice==Choice::Off{
                            ui.label("Stops Windows diagnostic data on supported editions, not traffic required for updates, services or apps.");
                        }else if edit.choice==Choice::Restore {
                            ui.label("The previous setting may allow more data to be sent.");
                        }else{ui.label(c.detail);}
                        let new_value=edit.after.value.map_or("remove value".into(),|v|format!("DWORD {v}"));
                        ui.label(p::small(t,format!("{}\\{}\\{}: {new_value}",c.scope.hive(),c.path,c.name)));
                    }
                }));
            }
        });
        if let Some(n) = remove {
            self.edits.remove(n);
        }
    }

    fn confirmation(&mut self, ctx: &Context, sys: &System, t: p::Palette) -> Option<Job> {
        let Some(edit) = self.edits.first() else {
            self.confirm = false;
            return None;
        };
        let scope = CONTROLS[edit.id].scope;
        let subject = if scope == Scope::Device {
            "all accounts on this PC"
        } else {
            "your account"
        };
        let title = format!("Apply {} changes to {subject}?", self.edits.len());
        let mut apply = false;
        if p::dialog(ctx, t, &title, |ui| {
            ui.label("Only the reviewed values will be changed. Use My changes to restore them before removing Privacy. You may need to sign out or restart.");
            ui.horizontal(|ui| {
                apply = p::primary(ui, t, "Apply changes").clicked();
                ui.button("Cancel").clicked() || apply
            })
            .inner
        }) {
            self.confirm = false;
            if apply {
                return Some(Job::Apply {
                    sys: sys.clone(),
                    scope,
                    edits: self.edits.clone(),
                });
            }
        }
        None
    }
}

impl Privacy {
    fn guide(&mut self, ui: &mut Ui) {
        let t = self.shell.t;
        ui.heading("Windows Settings");
        ui.label(p::small(t,"These shortcuts open Windows directly. Settings availability varies by edition and build. Return here and press F5 after a change."));
        ScrollArea::vertical().id_salt("guide").show(ui,|ui|{
            for (page,detail) in [
                (Page::Feedback,"Switch off Send optional diagnostic data to keep only required data on Home and Pro. You can also review inking and typing samples and request deletion of diagnostic data."),
                (Page::General,"Review advertising ID and personalized offers. Depending on your build, look under Recommendations & offers or Diagnostics & feedback."),
                (Page::Inking,"Manage your personal dictionary. This local feature is separate from sharing samples with Microsoft."),
                (Page::Speech,"Choose whether to use online speech recognition. Turning it off can affect voice typing."),
                (Page::Activity,"Review local activity history and clear it if desired. This is separate from diagnostic reporting.")
            ]{
                p::panel(ui,t,|ui|{
                    p::header(ui,page.title(),|ui|{
                        if ui.button("Open").clicked() && let Err(e)=page.open(self.hwnd){
                            self.shell.notice(e.to_string());
                        }
                    });
                    ui.label(detail);
                });
            }
        });
    }

    fn list(&mut self, ui: &mut Ui, state: &Snapshot) {
        let t = self.shell.t;
        let section = self.tab.section();
        let (scope, title) = match section {
            Tab::Diagnostics => (Some(Scope::Device), "Windows diagnostics"),
            Tab::Account => (Some(Scope::User), "Account preferences"),
            _ => (None, "Review checklist"),
        };
        let device = scope == Some(Scope::Device);
        p::header(ui, title, |ui| match &mut self.review {
            _ if matches!(self.tab, Tab::Inspect(_)) => {
                if ui.button("Back to overview").clicked() {
                    self.tab = Tab::Overview;
                }
                if ui.button("Show all").clicked() {
                    self.tab = section;
                }
            }
            Review::Checklist(checks) if scope.is_none() && !checks.is_empty() => {
                if ui.button("Clear list").clicked() {
                    checks.clear();
                }
            }
            Review::Changes(changes) if !changes.device_only => {
                let page = if device {
                    Page::Feedback
                } else {
                    Page::General
                };
                if ui.button("Open Settings").clicked()
                    && let Err(e) = page.open(self.hwnd)
                {
                    self.shell.notice(e.to_string());
                }
            }
            _ => {}
        });
        match &self.review {
            Review::Checklist(checks) if scope.is_none() => {
                if checks.is_empty() {
                    p::empty(
                        ui,
                        t,
                        "\u{e9d5}",
                        "Nothing on your checklist",
                        "Choose Add to review in Diagnostics or My account. Make any changes in Windows Settings.",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("See diagnostics").clicked() {
                            self.tab = Tab::Diagnostics;
                        }
                        if ui.button("See my account").clicked() {
                            self.tab = Tab::Account;
                        }
                    });
                    return;
                }
                ui.label("Open each item in Windows Settings to make changes, then press F5 to refresh. This checklist lasts until you close Privacy.");
            }
            Review::Checklist(_) => {
                ui.label("Open Windows Settings to make changes. Add items to Review to check them later without changing anything.");
            }
            Review::Changes(changes) => {
                if let Ok(sys) = &state.system {
                    changes.intro(ui, &mut self.shell, self.hwnd, sys, device);
                }
            }
        }
        if device {
            ui.horizontal_wrapped(|ui| {
                p::badge(
                    ui,
                    t,
                    &format!("Stored diagnostic level: {}", state.diagnostic_level()),
                );
                ui.label(p::small(
                    t,
                    "Policies can lower this level. Not a measurement of traffic.",
                ));
            });
        }
        if let Tab::Inspect(id) = self.tab {
            ScrollArea::vertical()
                .id_salt(("inspect", id))
                .show(ui, |ui| {
                    p::panel(ui, t, |ui| self.card(ui, state, id));
                    if matches!(self.review, Review::Changes(_)) {
                        let (page, hint) = CONTROLS[id]
                            .settings
                            .destination(state.system.as_ref().ok());
                        p::panel(ui, t, |ui| {
                            ui.label(hint);
                            if ui.button(format!("Open {}", page.title())).clicked()
                                && let Err(e) = page.open(self.hwnd)
                            {
                                self.shell.notice(e.to_string());
                            }
                        });
                    }
                });
            return;
        }
        if scope.is_some() {
            ui.horizontal(|ui| {
                let space = if matches!(self.review, Review::Checklist(_)) {
                    72.
                } else {
                    196.
                };
                p::search(
                    ui,
                    &mut self.filter,
                    "Find a setting",
                    ui.available_width() - space,
                );
                if p::glyph_button(ui, "\u{e711}", "Clear search").clicked() {
                    self.filter.clear();
                }
                if let Review::Changes(changes) = &mut self.review {
                    ui.toggle_value(&mut changes.changed_only, "My changes");
                }
            });
        }
        let mut filter = p::TextFilter::new(self.filter.trim());
        let mut shown = 0;
        ScrollArea::vertical().id_salt(("controls",self.tab)).show(ui, |ui| {
            for id in 0..CONTROLS.len() {
                if self.review.includes(id, scope, state, &mut filter) {
                    shown += 1;
                    ui.push_id(id, |ui| p::panel(ui, t, |ui| self.card(ui, state, id)));
                }
            }
            if shown == 0 {
                let hint = match self.review {
                    Review::Checklist(_) => "Clear the search to see all settings in this section.",
                    Review::Changes(_) => "Clear the search or turn off My changes to see all settings in this section.",
                };
                p::empty(ui, t, "\u{e721}", "No matching controls", hint);
            }
        });
    }

    fn card(&mut self, ui: &mut Ui, state: &Snapshot, id: usize) {
        let t = self.shell.t;
        let c = &CONTROLS[id];
        let result = &state.readings[id];
        ui.horizontal_wrapped(|ui| {
            ui.label(p::section(c.title));
            if let Ok(now) = result {
                let value = state.value_label(id);
                if now.guarded {
                    p::badge(ui, t, &format!("Stored: {value}"));
                    ui.colored_label(t.warning, "A policy may override this value.");
                } else {
                    p::badge(ui, t, &value);
                }
                if matches!(self.review, Review::Changes(_)) && now.receipt.is_some() {
                    ui.label(p::small(t, "Change recorded"));
                }
            }
            if self.tab == Tab::Review {
                ui.label(p::small(
                    t,
                    match c.scope {
                        Scope::Device => "Device policy",
                        Scope::User => "My account",
                    },
                ));
            }
        });
        match &mut self.review {
            Review::Checklist(checks) => {
                let (page, hint) = c.settings.destination(state.system.as_ref().ok());
                ui.label(hint);
                if result.is_err() {
                    ui.colored_label(
                        t.warning,
                        "Current value unavailable. Check Windows Settings.",
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button(format!("Open {}", page.title())).clicked()
                        && let Err(e) = page.open(self.hwnd)
                    {
                        self.shell.notice(e.to_string());
                    }
                    let selected = checks.contains(&id);
                    if ui
                        .button(if selected {
                            "Remove from review"
                        } else {
                            "Add to review"
                        })
                        .clicked()
                    {
                        if selected {
                            checks.remove(&id);
                        } else {
                            checks.insert(id);
                        }
                    }
                });
            }
            Review::Changes(changes) => {
                ui.label(c.detail);
                match result {
                    Err(e) => {
                        ui.colored_label(t.warning, e);
                    }
                    Ok(now) => {
                        if let Ok(sys) = &state.system {
                            changes.options(ui, &mut self.shell, sys, id, *now);
                        }
                    }
                }
            }
        }
        ui.collapsing("Windows value", |ui| {
            ui.label(p::small(
                t,
                format!("{}\\{}\\{}", c.scope.hive(), c.path, c.name),
            ));
        });
    }
}

impl Changes {
    fn intro(&self, ui: &mut Ui, shell: &mut p::Shell, hwnd: isize, sys: &System, device: bool) {
        let t = shell.t;
        if sys.managed {
            ui.colored_label(t.warning,"Windows reports device management or domain membership. These settings are read-only.");
        } else if device && !sys.supports_policy() {
            ui.label("This edition uses Windows Settings. In Diagnostics & feedback, turn off Send optional diagnostic data. Use My account for individual preferences.");
        } else if device && !self.admin {
            ui.horizontal_wrapped(|ui| {
                if p::primary(ui, t, "Open device controls as admin").clicked()
                    && let Err(e) = windows::device_window(hwnd)
                {
                    shell.notice(e.to_string());
                }
                ui.label(p::small(
                    t,
                    "Opens a separate review window. Nothing is applied automatically.",
                ));
            });
        } else {
            ui.label(if device {
                "Device limits affect all accounts. Select individual changes, then review."
            } else {
                "Choose account preferences independently. Use Review before anything changes."
            });
        }
    }

    fn options(
        &mut self,
        ui: &mut Ui,
        shell: &mut p::Shell,
        sys: &System,
        id: usize,
        now: Reading,
    ) {
        let t = shell.t;
        let c = &CONTROLS[id];
        let writable = match c.scope {
            Scope::Device => self.admin,
            Scope::User => !self.device_only,
        };
        let choices = match c.choices(sys, now) {
            Ok(choices) => choices,
            Err(e) => {
                ui.label(p::small(t, e.to_string()));
                return;
            }
        };
        if choices.contains(&Choice::Forget) {
            ui.colored_label(
                t.warning,
                "Changed outside Privacy. Forgetting the record keeps the current setting.",
            );
        }
        if self
            .edits
            .first()
            .is_some_and(|e| CONTROLS[e.id].scope != c.scope)
        {
            ui.label(p::small(
                t,
                "Review or clear your other selections before switching scope.",
            ));
            return;
        }
        let active = self.edits.iter().find(|e| e.id == id).map(|e| e.choice);
        ui.horizontal_wrapped(|ui| {
            if writable {
                ui.label(p::small(t, "Choose:"));
                for &choice in choices {
                    let on = Some(choice) == active;
                    if ui.selectable_label(on, c.button(choice)).clicked() {
                        self.edits.retain(|e| e.id != id);
                        if !on {
                            match Edit::plan(sys, id, now, choice) {
                                Ok(edit) => self.edits.push(edit),
                                Err(e) => shell.notice(e.to_string()),
                            }
                        }
                    }
                }
                if active.is_some() {
                    ui.colored_label(t.accent, "Pending");
                }
            } else {
                ui.label(p::small(
                    t,
                    format!(
                        "Admin controls: {}",
                        choices
                            .iter()
                            .map(|&ch| c.button(ch))
                            .collect::<Vec<_>>()
                            .join(" or ")
                    ),
                ));
            }
        });
    }
}
