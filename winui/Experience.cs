using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using System.ComponentModel;
using System.Diagnostics;
using System.Text.Json;
using Windows.System;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private sealed record Choice(string Key, string Label, bool Active);

    private sealed record Reading(int Id, string Title, string Scope, string Priority, string ReadingText,
        string Note, string Detail, bool Selected, string Page, string Hint, string Path,
        uint? Raw, string? Error, string? StoredPath, string Route, bool Recorded, Choice[] Options, string? Reason);

    private sealed record Change(int? Id, string Title, string Before, string Now);

    private sealed record Pending(int Id, string Action, string Before, string After, string Note, bool Forget);

    private sealed record Snapshot(long Checks, int Selected, string Mode, string? System, string? SystemError,
        string Reported, string Policy, uint? StoredValue, string? StoredError, string Samples, string SamplePolicy,
        string Offers, string Ad, Reading[] Rows, Change[] Baseline, Change[] Last, bool Portable, bool Device,
        bool CanElevate, Pending[] Pending, ulong? Ticket, string? Outcome, bool Verified);

    private static TextBlock Detail(string text) =>
        new() { Text = text, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };

    private static FrameworkElement Tile(string label, string value, string related)
    {
        var heading = Heading(value);
        heading.TextWrapping = TextWrapping.Wrap;
        return Card(new StackPanel { Spacing = 6, Children = { Caption(label), heading, Detail(related) } });
    }

    private static Grid Highlights(Snapshot data)
    {
        var tiles = new Grid { ColumnSpacing = 10 };
        void Add(FrameworkElement element)
        {
            Grid.SetColumn(element, tiles.ColumnDefinitions.Count);
            tiles.ColumnDefinitions.Add(new ColumnDefinition());
            tiles.Children.Add(element);
        }
        Add(Tile("Stored diagnostics", data.Reported, $"Policy: {data.Policy}"));
        if (data.Device)
            Add(Tile("Inking and typing policy", data.SamplePolicy, "Across all accounts"));
        else
        {
            Add(Tile("Inking and typing", data.Samples, $"Policy: {data.SamplePolicy}"));
            Add(Tile("Personalized offers", data.Offers, $"Advertising ID: {data.Ad}"));
        }
        return tiles;
    }

    private static Expander Evidence(Reading item, Snapshot data)
    {
        static string Value(uint? n, string? error) => error ?? (n.HasValue ? $"DWORD: {n}" : "Not set");
        var panel = new StackPanel { Spacing = 6 };
        if (item.StoredPath != null)
        {
            panel.Children.Add(Caption("Stored diagnostic level"));
            panel.Children.Add(Detail(item.StoredPath));
            panel.Children.Add(Detail(Value(data.StoredValue, data.StoredError)));
        }
        panel.Children.Add(Caption(item.Scope == "Device" ? "Device policy" : "Account preference"));
        panel.Children.Add(Detail(item.Path));
        panel.Children.Add(Detail(Value(item.Raw, item.Error)));
        return new Expander
        {
            Header = "Windows values", Content = panel, HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch
        };
    }

    private static async Task OpenSettings(string topic)
    {
        var route = topic switch
        {
            "feedback" => "ms-settings:privacy-feedback",
            "general" => "ms-settings:privacy-general",
            "inking" => "ms-settings:privacy-speechtyping",
            "speech" => "ms-settings:privacy-speech",
            "activity" => "ms-settings:privacy-activityhistory",
            _ => throw new InvalidOperationException("No Windows Settings page for this item.")
        };
        if (!await Launcher.LaunchUriAsync(new Uri(route)))
            throw new InvalidOperationException("Open Settings › Privacy & security directly. On Windows 10, choose Privacy.");
    }

    private void BuildPages()
    {
        Snapshot? snapshot = null;
        DateTime lastCheck = default;
        bool busy = false;
        int page = 0;
        int? focused = null;
        var headers = new List<(ProgressRing Ring, Button Review)>();
        var summary = new StackPanel { Spacing = 10 };
        var matches = new StackPanel { Spacing = 8 };
        var query = new TextBox { PlaceholderText = "Search privacy settings (Ctrl+F)", MaxLength = 200 };
        var filter = new ComboBox { ItemsSource = new[] { "All readings", "Review first", "Verify", "Other" }, SelectedIndex = 0, Width = 158 };
        var order = new ComboBox { ItemsSource = new[] { "Priority", "Name", "Scope" }, SelectedIndex = 0, Width = 118 };
        var comparison = new ComboBox { ItemsSource = new[] { "Since opening", "Last check" }, SelectedIndex = 0, Width = 178 };
        AutomationProperties.SetName(query, "Search all privacy settings");
        AutomationProperties.SetName(filter, "Reading priority");
        AutomationProperties.SetName(order, "Sort readings");
        AutomationProperties.SetName(comparison, "Compare current readings against");
        var search = Row(filter, query, ActionButton("Reset", () =>
        {
            filter.SelectedIndex = 0;
            query.Text = "";
            return Task.CompletedTask;
        }));
        var sections = Enumerable.Range(0, 6).Select(_ => new StackPanel { Spacing = 10 }).ToArray();
        var views = sections.Select(s => new ScrollViewer { Content = s, Padding = new(0, 0, 10, 0) }).ToArray();
        var changes = new StackPanel { Spacing = 10 };
        sections[0].Children.Add(summary);
        sections[0].Children.Add(search);
        var sort = Row(Caption("Sort by"), order, ActionButton("Windows Settings guide", () => { GoTo(5); return Task.CompletedTask; }));
        sections[0].Children.Add(sort);
        sections[0].Children.Add(matches);
        var sectionQuery = new[] { new TextBox { PlaceholderText = "Search device policies" }, new TextBox { PlaceholderText = "Search account preferences" } };
        var mine = new[] { new CheckBox { Content = "My changes" }, new CheckBox { Content = "My changes" } };
        var sectionTools = new Grid[2];
        var sectionRows = new[] { new StackPanel { Spacing = 10 }, new StackPanel { Spacing = 10 } };
        for (int i = 0; i < 2; i++)
        {
            var input = sectionQuery[i];
            input.MaxLength = 200;
            AutomationProperties.SetName(input, input.PlaceholderText);
            input.TextChanged += (_, _) => Render();
            mine[i].Click += (_, _) => Render();
            sectionTools[i] = Row(new FontIcon { Glyph = "\uE721" }, input, mine[i]);
            sectionTools[i].Visibility = Visibility.Collapsed;
            sections[i + 1].Children.Add(sectionTools[i]);
            sections[i + 1].Children.Add(sectionRows[i]);
        }
        sections[4].Children.Add(comparison);
        sections[4].Children.Add(changes);
        sort.Visibility = search.Visibility = comparison.Visibility = Visibility.Collapsed;

        CanClosePreviewAsync = async () =>
        {
            if (busy) { Notify("Wait for the current check to finish."); return false; }
            return snapshot is not { Selected: > 0 } and not { Pending.Length: > 0 } ||
                await ConfirmAsync("Discard pending items?", "Unsaved choices and the temporary checklist will be lost. Closing does not undo applied changes.", "Discard");
        };

        Task Open(Reading item)
        {
            focused = item.Id;
            int target = item.Scope == "Device" ? 1 : 2;
            GoTo(target);
            views[target].ChangeView(null, 0, null, true);
            return Task.CompletedTask;
        }

        Button ViewButton(Reading item)
        {
            var button = ActionButton("View", () => Open(item));
            AutomationProperties.SetName(button, $"View {item.Title}");
            return button;
        }

        static StackPanel Title(Reading item) => new() { Spacing = 4, Children = {
            Caption($"{item.Scope}  ·  {item.Priority}{(item.Selected ? "  ·  Checklist" : "")}{(item.Recorded ? "  ·  Change recorded" : "")}{(item.Options.Any(o => o.Active) ? "  ·  Pending" : "")}"),
            Label(item.Title), Detail(item.ReadingText)
        }};

        static bool Contains(Reading item, string text) =>
            string.Join(" ", item.Title, item.Scope, item.ReadingText, item.Note, item.Detail, item.Page, item.Hint, item.Path)
                .Contains(text, StringComparison.CurrentCultureIgnoreCase);

        void ShowMatches()
        {
            matches.Children.Clear();
            if (snapshot == null) return;
            string text = query.Text.Trim();
            var rows = snapshot.Rows.Where(r =>
                (filter.SelectedIndex <= 0 || r.Priority == filter.SelectedItem as string) && Contains(r, text));
            rows = order.SelectedIndex switch
            {
                1 => rows.OrderBy(r => r.Title),
                2 => rows.OrderBy(r => r.Scope).ThenBy(r => r.Title),
                _ => rows
            };
            foreach (var item in rows)
            {
                var title = Title(item);
                if (snapshot.Baseline.Any(change => change.Id == item.Id))
                    title.Children.Add(Caption("Changed since opening"));
                title.Children.Add(Detail(item.Note));
                var explanation = new StackPanel { Spacing = 6 };
                if (item.Detail != item.Note) explanation.Children.Add(Detail(item.Detail));
                explanation.Children.Add(Detail($"{item.Page}: {item.Hint}"));
                title.Children.Add(new Expander { Header = "Why this matters", Content = explanation,
                    HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch });
                var icon = new FontIcon { Glyph = item.Priority switch
                    { "Verify" => "\uE7BA", "Review first" => "\uE946", _ => "\uE8A5" } };
                matches.Children.Add(Card(Row(icon, title, ViewButton(item))));
            }
            if (matches.Children.Count == 0)
                matches.Children.Add(Card(Detail("No readings match. Reset to show all account and device settings.")));
        }

        void Overview(Snapshot data)
        {
            summary.Children.Add(Highlights(data));
            var context = new StackPanel { Spacing = 6 };
            context.Children.Add(Label(data.System ?? "Windows details unavailable"));
            context.Children.Add(Detail(data.Mode));
            if (data.SystemError != null) context.Children.Add(Detail(data.SystemError));
            context.Children.Add(Detail("Stored values do not measure uploads. No policy means Windows Settings decides. Viewing a reading never changes Windows."));
            if (data.Portable)
                context.Children.Add(Detail("Direct changes require review and confirmation. Restore records for this preview are separate from the classic app."));
            summary.Children.Add(Card(context));
            summary.Children.Add(Label($"{data.Rows.Count(r => r.Priority == "Review first")} to review  ·  {data.Rows.Count(r => r.Priority == "Verify")} to verify  ·  Checked {lastCheck:G}"));
            Task Compare(int index)
            {
                comparison.SelectedIndex = index;
                GoTo(4);
                views[4].ChangeView(null, 0, null, true);
                return Task.CompletedTask;
            }
            summary.Children.Add(new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, Children = {
                ActionButton($"Since opening ({data.Baseline.Length})", () => Compare(0)),
                ActionButton($"Last check ({data.Last.Length})", () => Compare(1))
            }});
            ShowMatches();
        }

        void ShowChanges()
        {
            changes.Children.Clear();
            if (snapshot is not Snapshot data) return;
            changes.Children.Add(Detail("Compare local readings, including availability and policy flags. This history is kept only in this window and cannot tell who changed a setting."));
            if (data.Checks < 2)
            {
                changes.Children.Add(Card(Detail("Refresh (F5) to compare with the first check in this window.")));
                return;
            }
            var list = comparison.SelectedIndex == 0 ? data.Baseline : data.Last;
            changes.Children.Add(Label($"{list.Length} differences  ·  Latest check {lastCheck:G}"));
            if (list.Length == 0) changes.Children.Add(Card(Detail("No observed differences for this comparison.")));
            foreach (var item in list)
            {
                var block = new StackPanel { Spacing = 6, Children = {
                    Label(item.Title), Caption("Before"), Detail(item.Before), Caption("Now"), Detail(item.Now)
                }};
                if (item.Id is int id && data.Rows.FirstOrDefault(r => r.Id == id) is Reading row)
                    block.Children.Add(ViewButton(row));
                changes.Children.Add(Card(block));
            }
        }

        async Task OpenDeviceControls()
        {
            if (snapshot is not { CanElevate: true } || busy) return;
            if (!await ConfirmAsync("Open device controls as administrator?",
                "Windows will ask for permission to open a separate device-only review. No selections or paths are passed. No changes are applied on opening.", "Open device controls")) return;
            string exe = Path.Combine(AppContext.BaseDirectory, "RustyPrivacy.exe");
            if (!string.Equals(exe, Environment.ProcessPath, StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException("Open the installed preview executable directly to use device controls.");
            try
            {
                using var process = Process.Start(new ProcessStartInfo(exe)
                {
                    WorkingDirectory = AppContext.BaseDirectory, UseShellExecute = true, Verb = "runas"
                }) ?? throw new InvalidOperationException("The device controls did not open.");
                Notify("Review changes in the administrator window. Return here and refresh afterwards.");
            }
            catch (Win32Exception error) when (error.NativeErrorCode == 1223)
            {
                Notify("Administrator review cancelled. Nothing was changed.");
            }
        }

        void Guide(Snapshot data, StackPanel panel)
        {
            panel.Children.Add(Heading("Windows Settings"));
            panel.Children.Add(Detail("Availability varies by edition and build. These shortcuts open the corresponding page, not an individual policy. Press F5 after making changes."));
            void Add(string title, string route, string detail)
            {
                var card = new StackPanel { Spacing = 8, Children = { Heading(title), Detail(detail) } };
                if (!data.Device) card.Children.Add(ActionButton($"Open {title}", () => OpenSettings(route)));
                panel.Children.Add(Card(card));
            }
            if (data.Device) panel.Children.Add(Detail("Use a standard window to open personal Windows Settings pages."));
            Add("Diagnostics & feedback", "feedback", "Turn off Send optional diagnostic data to limit reporting. Required data remains on Home and Pro. Review sample sharing or request deletion of previously collected data separately.");
            Add("General privacy", "general", "Review the advertising ID and personalized offers. Depending on the Windows build, look under Recommendations & offers or Diagnostics & feedback.");
            Add("Inking & typing personalization", "inking", "Manage the local dictionary. This is separate from sharing samples.");
            Add("Speech", "speech", "Review online recognition. Turning it off may affect voice typing.");
            Add("Activity history", "activity", "Inspect local activity history. This is separate from diagnostic reporting.");
        }

        async Task ConfirmChanges()
        {
            if (busy || page != 3) return;
            await Run(new { op = "prepare" });
            if (snapshot is not { Ticket: ulong ticket } plan) return;
            string scope = plan.Device ? "all accounts on this PC" : "your account";
            string edits = string.Join(Environment.NewLine, plan.Pending.Select(edit =>
                $"{plan.Rows.Single(item => item.Id == edit.Id).Title}: {edit.Action}"));
            bool accepted = page == 3 && await ConfirmAsync($"Apply {plan.Pending.Length} changes to {scope}?",
                $"{edits}\n\nRestore your changes with My changes before removing this preview. Forget record removes only a stale restore entry. You may need to sign out or restart.", "Apply changes");
            if (!accepted)
            {
                await Run(new { op = "withdraw" });
                return;
            }
            if (snapshot.Ticket != ticket || page != 3)
                throw new InvalidOperationException("The review changed. Recheck the choices before applying.");
            await Run(new { op = "apply", ticket, confirmed = true }, true);
        }

        void PendingChanges(Snapshot data, StackPanel panel)
        {
            if (!data.Portable) return;
            if (data.Outcome != null)
                panel.Children.Add(Card(Detail(data.Outcome)));
            panel.Children.Add(Heading($"{data.Pending.Length} pending changes"));
            if (data.Pending.Length == 0)
            {
                panel.Children.Add(Detail("Choose a setting first. Use My changes in its section to review restore records for this preview."));
                return;
            }
            panel.Children.Add(Detail(data.Device
                ? "These policies affect every account. They can lock related switches until restored."
                : "Changes affect this Windows account. Restoring an advertising preference does not recover its former ID."));
            foreach (var edit in data.Pending)
            {
                var item = data.Rows.Single(r => r.Id == edit.Id);
                var block = new StackPanel { Spacing = 8 };
                block.Children.Add(Heading($"{item.Title}  ·  {edit.Action}"));
                if (!edit.Forget)
                {
                    block.Children.Add(Detail($"Before: {edit.Before}\nAfter: {edit.After}"));
                    block.Children.Add(Detail(item.Path));
                }
                block.Children.Add(Detail(edit.Note));
                block.Children.Add(ActionButton("Remove from pending", () => Run(new { op = "unstage", id = item.Id })));
                panel.Children.Add(Card(block));
            }
            panel.Children.Add(ActionButton("Clear pending", async () =>
            {
                if (await ConfirmAsync("Clear all pending choices?", "This does not undo earlier changes or remove the checklist.", "Clear pending"))
                    await Run(new { op = "unstage" });
            }));
            panel.Children.Add(ActionButton("Continue to confirmation…", ConfirmChanges));
        }

        void Section(Snapshot data, StackPanel panel)
        {
            if (page == 3)
            {
                PendingChanges(data, panel);
                panel.Children.Add(Heading($"{data.Selected} on the checklist"));
                panel.Children.Add(Detail("The temporary checklist is for reference only. These items are not applied. Removing a check does not undo any Windows changes."));
                if (data.Selected == 0)
                {
                    panel.Children.Add(ActionButton("Browse settings", () => { GoTo(0); return Task.CompletedTask; }));
                    return;
                }
                panel.Children.Add(ActionButton("Clear checklist", async () =>
                {
                    if (await ConfirmAsync("Clear the checklist?", "Only this window’s review list will be cleared.", "Clear"))
                        await Run(new { op = "clear" });
                }));
            }
            else
            {
                sectionTools[page - 1].Visibility = ShowIf(focused == null && !(data.Device && page == 2));
                mine[page - 1].Visibility = ShowIf(data.Portable);
                if (data.Device && page == 2)
                {
                    panel.Children.Add(Card(Detail("This administrator window is for device policies only. Open Privacy normally for your account.")));
                    return;
                }
                panel.Children.Add(Detail(data.Mode));
                panel.Children.Add(Detail(page == 1
                    ? "Device policies apply across accounts. No policy does not mean reporting is off."
                    : "These preferences apply to this Windows account. Offers and advertising ID do not set the diagnostic level."));
                if (page == 1 && data.CanElevate)
                    panel.Children.Add(ActionButton("Open device controls as admin…", OpenDeviceControls));
                if (focused != null)
                {
                    panel.Children.Add(ActionButton("Show all", () =>
                    {
                        focused = null;
                        sectionQuery[page - 1].Text = "";
                        mine[page - 1].IsChecked = false;
                        Render();
                        return Task.CompletedTask;
                    }));
                    panel.Children.Add(ActionButton("Back to overview", () => { GoTo(0); return Task.CompletedTask; }));
                }
            }
            var entries = data.Rows.Where(r => page == 3 ? r.Selected :
                r.Scope == (page == 1 ? "Device" : "My account") &&
                (focused != null ? focused == r.Id : (!data.Portable || mine[page - 1].IsChecked != true || r.Recorded)
                    && Contains(r, sectionQuery[page - 1].Text.Trim()))).ToArray();
            if (entries.Length == 0) panel.Children.Add(Card(Detail("No settings match. Clear the search or My changes filter.")));
            foreach (var item in entries)
            {
                var block = Title(item);
                block.Spacing = 8;
                block.Children.Add(Detail(item.Note));
                if (item.Detail != item.Note) block.Children.Add(Detail(item.Detail));
                if (page != 3)
                {
                    if (item.Reason != null) block.Children.Add(Caption(item.Reason));
                    if (item.Options.Length > 0)
                    {
                        block.Children.Add(Caption("Select an action to stage it for review. Select again to remove it."));
                        if (item.Options.Any(o => o.Key == "forget"))
                            block.Children.Add(Detail("The setting changed outside Privacy. Forgetting the record does not restore the setting."));
                        foreach (var option in item.Options)
                        {
                            var choice = ActionButton(option.Active ? $"{option.Label}  ·  Pending" : option.Label,
                                () => Run(new { op = "choose", checks = data.Checks, id = item.Id, key = option.Key }), option.Active);
                            AutomationProperties.SetName(choice, $"{choice.Content}: {item.Title}");
                            block.Children.Add(choice);
                        }
                    }
                }
                block.Children.Add(Label($"Settings  ›  Privacy & security  ›  {item.Page}"));
                block.Children.Add(Detail(item.Hint));
                if (!data.Device) block.Children.Add(ActionButton($"Open {item.Page}", () => OpenSettings(item.Route)));
                var toggle = ActionButton(item.Selected ? "Remove from checklist" : "Add to checklist",
                    () => Run(new { op = "mark", id = item.Id, selected = !item.Selected }));
                AutomationProperties.SetName(toggle, $"{toggle.Content}: {item.Title}");
                block.Children.Add(toggle);
                block.Children.Add(Evidence(item, data));
                panel.Children.Add(Card(block));
            }
        }

        void Render()
        {
            var panel = page switch { 0 => summary, 1 or 2 => sectionRows[page - 1], 4 => changes, _ => sections[page] };
            panel.Children.Clear();
            if (snapshot is not Snapshot data)
            {
                panel.Children.Add(Card(Detail(busy ? "Checking Windows privacy preferences and policies…" : "No readings available. Refresh to try again.")));
                return;
            }
            sort.Visibility = search.Visibility = comparison.Visibility = Visibility.Visible;
            if (page == 0) Overview(data);
            else if (page == 4) ShowChanges();
            else if (page == 5) Guide(data, panel);
            else Section(data, panel);
        }

        async Task Run(object request, bool refresh = false)
        {
            if (busy) { Notify("A check is already in progress."); return; }
            busy = true;
            foreach (var (ring, _) in headers) ring.IsActive = true;
            if (snapshot == null) Render();
            try
            {
                var response = await CallAsync(request);
                var data = response.Deserialize<Snapshot>(JsonSerializerOptions.Web)
                    ?? throw new InvalidOperationException("No settings returned. Refresh to retry.");
                if (refresh)
                {
                    lastCheck = DateTime.Now;
                    if (snapshot != null && data.Checks == 1)
                        Notify("The review engine restarted. This is a new comparison and checklist.", InfoBarSeverity.Warning);
                    else if (data.Outcome != null)
                        Notify(data.Outcome, data.Verified ? InfoBarSeverity.Success : InfoBarSeverity.Warning);
                    else if (snapshot != null && snapshot.Pending.Length > data.Pending.Length)
                        Notify("Readings or access changed. Outdated pending choices were cleared.", InfoBarSeverity.Warning);
                }
                bool startDevice = snapshot == null && data.Device && page == 0;
                snapshot = data;
                foreach (var (_, review) in headers) review.Content = $"Review ({data.Selected + data.Pending.Length})";
                if (startDevice) GoTo(1);
            }
            finally
            {
                busy = false;
                foreach (var (ring, _) in headers) ring.IsActive = false;
                Render();
            }
        }

        Task Refresh() => Run(new { op = "refresh" }, true);

        void Register(int index, string name, string glyph)
        {
            var ring = new ProgressRing { Width = 22, Height = 22, IsActive = false };
            AutomationProperties.SetName(ring, "Checking settings");
            var review = ActionButton("Review (0)", () => { GoTo(3); return Task.CompletedTask; });
            headers.Add((ring, review));
            var bar = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10, Children = { ring } };
            if (index != 3) bar.Children.Add(review);
            bar.Children.Add(ActionButton("Refresh", Refresh, true));
            AddPage(name, glyph, views[index], () =>
            {
                if (page != index && page is 1 or 2) focused = null;
                page = index;
                if (snapshot == null && !busy) return Refresh();
                Render();
                return Task.CompletedTask;
            }, bar);
        }

        query.TextChanged += (_, _) => ShowMatches();
        filter.SelectionChanged += (_, _) => ShowMatches();
        order.SelectionChanged += (_, _) => ShowMatches();
        comparison.SelectionChanged += (_, _) => ShowChanges();
        AddAccelerator(VirtualKey.F5, VirtualKeyModifiers.None, async () => await GuardAsync(Refresh));
        AddAccelerator(VirtualKey.F, VirtualKeyModifiers.Control, () =>
        {
            TextBox input;
            if (page is 1 or 2 && sectionTools[page - 1].Visibility == Visibility.Visible)
                input = sectionQuery[page - 1];
            else
            {
                GoTo(0);
                input = query;
            }
            input.Focus(FocusState.Keyboard);
            input.SelectAll();
        });
        Register(0, "Overview", "\uE80F");
        Register(1, "Diagnostics", "\uE9D9");
        Register(2, "My account", "\uE77B");
        Register(3, "Review", "\uE9D5");
        Register(4, "Changes", "\uE81C");
        Register(5, "Windows Settings", "\uE713");
    }
}
