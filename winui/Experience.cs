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

    private static TextBlock Wrap(TextBlock text)
    {
        text.TextWrapping = TextWrapping.Wrap;
        text.TextTrimming = TextTrimming.None;
        return text;
    }

    private static TextBlock Hint(string text) => Wrap(Caption(text));
    private static TextBlock Subheading(string text) => Wrap(Heading(text));

    private static FrameworkElement WithTools(ScrollViewer scroll, FrameworkElement? tools)
    {
        if (tools == null) return scroll;
        tools.Margin = new(0, 0, 10, 10);
        var page = new Grid();
        page.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        page.RowDefinitions.Add(new RowDefinition());
        Grid.SetRow(scroll, 1);
        page.Children.Add(tools);
        page.Children.Add(scroll);
        return page;
    }

    private static Grid Highlights(Snapshot data)
    {
        static Grid Value(string label, string reading)
        {
            var value = Detail(reading);
            value.TextAlignment = TextAlignment.Right;
            return RustyUi.Cells((Hint(label), .84), (value, 1.16));
        }
        static Border Group(string title, Grid one, Grid two) =>
            Card(new StackPanel { Spacing = 7, Children = { Subheading(title), one, two } });

        var groups = new List<FrameworkElement>
        {
            Group("Device diagnostics", Value("Stored level", data.Reported), Value("Policy", data.Policy))
        };
        if (data.Device)
            groups.Add(Group("Inking & typing", Value("Policy", data.SamplePolicy), Value("Scope", "All accounts")));
        else
        {
            groups.Add(Group("Inking & typing", Value("My account", data.Samples), Value("Policy", data.SamplePolicy)));
            groups.Add(Group("Personalization", Value("Offers", data.Offers), Value("Advertising ID", data.Ad)));
        }
        return RustyUi.Tiles(groups, 209, 3);
    }

    private static StackPanel Identity(Reading item, bool changed)
    {
        var flags = new List<string> { item.Scope };
        if (item.Selected) flags.Add("Checklist");
        if (item.Recorded) flags.Add("Change recorded");
        if (item.Options.Any(option => option.Active)) flags.Add("Pending");
        if (changed) flags.Add("Changed since opening");
        return new StackPanel { Spacing = 4, Children = {
            Subheading(item.Title), Hint(string.Join("  ·  ", flags))
        }};
    }

    private static Expander Disclosure(string label, string subject, UIElement body)
    {
        var expander = new Expander
        {
            Header = label, Content = body, HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch
        };
        AutomationProperties.SetName(expander, $"{label}: {subject}");
        return expander;
    }

    private static Expander Evidence(Reading item, Snapshot data)
    {
        static Grid Value(string label, string path, uint? raw, string? error)
        {
            var name = new StackPanel { Spacing = 4, Children = { Hint(label), Detail(path) } };
            var value = raw.HasValue && error == null
                ? RustyUi.Cell($"DWORD: {raw}", true)
                : Detail(error ?? "Not set");
            value.IsTextSelectionEnabled = true;
            value.TextAlignment = TextAlignment.Right;
            return RustyUi.Pair(name, value, 496, 2.65);
        }
        var panel = new StackPanel { Spacing = 12 };
        if (item.StoredPath != null)
            panel.Children.Add(Value("Stored diagnostic level", item.StoredPath, data.StoredValue, data.StoredError));
        panel.Children.Add(Value(item.Scope == "Device" ? "Device policy" : "Account preference",
            item.Path, item.Raw, item.Error));
        return Disclosure("Windows values", item.Title, panel);
    }

    private static Grid ValuePair(string previous, string next, string before, string after)
    {
        static StackPanel Column(string label, string value) =>
            new() { Spacing = 4, Children = { Hint(label), Detail(value) } };
        return RustyUi.Cells((Column(previous, before), 1), (Column(next, after), 1));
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
        var query = new TextBox { PlaceholderText = "Search settings (Ctrl+F)", MaxLength = 200 };
        var filter = new ComboBox { ItemsSource = new[] { "All readings", "Review first", "Verify", "Other" }, SelectedIndex = 0, Width = 140 };
        var order = new ComboBox { ItemsSource = new[] { "Priority", "Name", "Scope" }, SelectedIndex = 0, Width = 116 };
        var comparison = new ComboBox { ItemsSource = new[] { "Since opening", "Last check" }, SelectedIndex = 0, Width = 178 };
        AutomationProperties.SetName(query, "Search all privacy settings");
        AutomationProperties.SetName(filter, "Reading priority");
        AutomationProperties.SetName(order, "Sort readings");
        AutomationProperties.SetName(comparison, "Compare current readings against");
        var sections = Enumerable.Range(0, 6).Select(_ => new StackPanel { Spacing = 10 }).ToArray();
        var views = sections.Select(s => new ScrollViewer { Content = s, Padding = new(0, 0, 10, 0) }).ToArray();
        var changes = new StackPanel { Spacing = 10 };
        var readingCount = RustyUi.Cell("", muted: true);
        AutomationProperties.SetLiveSetting(readingCount, Microsoft.UI.Xaml.Automation.Peers.AutomationLiveSetting.Polite);
        Task ResetOverview()
        {
            filter.SelectedIndex = 0;
            query.Text = "";
            views[0].ChangeView(null, 0, null, true);
            query.Focus(FocusState.Keyboard);
            return Task.CompletedTask;
        }
        var sortLabel = Caption("Sort by");
        sortLabel.Margin = new(0, 8, 0, 0);
        var sort = RustyUi.Toolbar(sortLabel, order,
            ActionButton("Settings guide", () => { GoTo(5); return Task.CompletedTask; }));
        sort.HorizontalAlignment = HorizontalAlignment.Right;
        var search = RustyUi.Pair(Row(filter, query, ActionButton("Reset", ResetOverview)), sort, 674, 1.4);
        sections[0].Children.Add(summary);
        sections[0].Children.Add(readingCount);
        sections[0].Children.Add(matches);
        var sectionQuery = new[] { new TextBox { PlaceholderText = "Search device policies" }, new TextBox { PlaceholderText = "Search account preferences" } };
        var mine = new[] { new CheckBox { Content = "My changes" }, new CheckBox { Content = "My changes" } };
        var sectionTools = new Grid[2];
        var sectionRows = new[] { new StackPanel { Spacing = 10 }, new StackPanel { Spacing = 10 } };
        var comparisonTools = Row(RustyUi.Cell("Compare", muted: true), comparison,
            ActionButton("View readings", () => { GoTo(0); return Task.CompletedTask; }));
        for (int i = 0; i < 2; i++)
        {
            var input = sectionQuery[i];
            input.MaxLength = 200;
            AutomationProperties.SetName(input, input.PlaceholderText);
            int index = i + 1;
            void FilterSection()
            {
                if (page != index) return;
                Render();
                views[index].ChangeView(null, 0, null, true);
            }
            input.TextChanged += (_, _) => FilterSection();
            mine[i].Click += (_, _) => FilterSection();
            sectionTools[i] = Row(new FontIcon { Glyph = "\uE721" }, input, mine[i]);
            sectionTools[i].Visibility = Visibility.Collapsed;
            sections[i + 1].Children.Add(sectionRows[i]);
        }
        sections[4].Children.Add(changes);
        search.Visibility = comparisonTools.Visibility = readingCount.Visibility = Visibility.Collapsed;
        FrameworkElement?[] tools = [search, sectionTools[0], sectionTools[1], null, comparisonTools, null];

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

        static bool Contains(Reading item, string text) =>
            string.Join(" ", item.Title, item.Scope, item.ReadingText, item.Note, item.Detail, item.Page, item.Hint, item.Path)
                .Contains(text, StringComparison.CurrentCultureIgnoreCase);

        void ShowMatches()
        {
            matches.Children.Clear();
            if (snapshot is not Snapshot data) return;
            string text = query.Text.Trim();
            summary.Visibility = ShowIf(text.Length == 0 && filter.SelectedIndex <= 0);
            var rows = data.Rows.Where(r =>
                (filter.SelectedIndex <= 0 || r.Priority == filter.SelectedItem as string) && Contains(r, text));
            rows = order.SelectedIndex switch
            {
                1 => rows.OrderBy(r => r.Title),
                2 => rows.OrderBy(r => r.Scope).ThenBy(r => r.Title),
                _ => rows
            };
            var results = rows.ToArray();
            int review = results.Count(item => item.Priority == "Review first");
            int verify = results.Count(item => item.Priority == "Verify");
            readingCount.Text = $"{results.Length} of {data.Rows.Length} settings  ·  {review} to review  ·  {verify} to verify";
            if (results.Length == 0)
            {
                matches.Children.Add(RustyUi.Empty("\uE721", "No matching settings",
                    "Try a shorter search or change the priority to All readings."));
                matches.Children.Add(ActionButton("Show all readings", ResetOverview));
                return;
            }
            foreach (var item in results)
            {
                var name = Identity(item, data.Baseline.Any(change => change.Id == item.Id));
                var reading = new StackPanel { Spacing = 4, Children = { Detail(item.ReadingText), Hint(item.Note) } };
                var priority = new Grid { Width = 90, Children = { RustyUi.Badge(item.Priority) } };
                var row = Row(priority, RustyUi.Pair(name, reading, 504, .85), ViewButton(item));
                var explanation = new StackPanel { Spacing = 6 };
                if (item.Detail != item.Note) explanation.Children.Add(Detail(item.Detail));
                explanation.Children.Add(Detail($"{item.Page}: {item.Hint}"));
                matches.Children.Add(Card(new StackPanel { Spacing = 8, Children = {
                    row, Disclosure("Why this matters", item.Title, explanation)
                }}));
            }
        }

        void Overview(Snapshot data)
        {
            summary.Children.Add(Highlights(data));
            var context = new StackPanel { Spacing = 5, Children = {
                Subheading(data.System ?? "Windows details unavailable"), Detail(data.Mode)
            }};
            if (data.SystemError != null) context.Children.Add(Detail(data.SystemError));
            if (data.Portable)
                context.Children.Add(Hint("Direct changes require confirmation. Restore records are separate from the classic app."));
            Task Compare(int index)
            {
                comparison.SelectedIndex = index;
                GoTo(4);
                views[4].ChangeView(null, 0, null, true);
                return Task.CompletedTask;
            }
            var session = new StackPanel { Spacing = 7, Children = {
                Subheading($"Checked {lastCheck:G}"),
                RustyUi.Toolbar(ActionButton($"Since opening ({data.Baseline.Length})", () => Compare(0)),
                    ActionButton($"Last check ({data.Last.Length})", () => Compare(1))),
                Hint("Refresh with F5 after using Windows Settings. View opens a reading without changing it.")
            }};
            summary.Children.Add(RustyUi.Inset(RustyUi.Pair(context, session, 666, 1.15)));
            summary.Children.Add(Hint("These are stored values, not measured uploads. No policy means Windows Settings decides. Sharing samples also requires optional diagnostics."));
            ShowMatches();
        }

        void ShowChanges()
        {
            changes.Children.Clear();
            if (snapshot is not Snapshot data) return;
            changes.Children.Add(Hint("Comparisons include availability and policy flags. They stay in this window and cannot tell who changed a setting."));
            if (data.Checks < 2)
            {
                changes.Children.Add(RustyUi.Empty("\uE895", "Opening readings captured",
                    $"Checked {lastCheck:G}. Refresh with F5 after using Windows Settings to compare readings."));
                return;
            }
            bool baseline = comparison.SelectedIndex == 0;
            var list = baseline ? data.Baseline : data.Last;
            if (list.Length == 0)
            {
                changes.Children.Add(RustyUi.Empty("\uE73E", "No observed differences",
                    $"The readings at {lastCheck:G} match the {(baseline ? "opening" : "previous")} check."));
                return;
            }
            changes.Children.Add(Subheading($"{list.Length} {(list.Length == 1 ? "difference" : "differences")}  ·  Latest check {lastCheck:G}"));
            foreach (var item in list)
            {
                var block = new StackPanel { Spacing = 7, Children = { Subheading(item.Title) } };
                if (item.Id is int id && data.Rows.FirstOrDefault(r => r.Id == id) is Reading row)
                    block.Children.Add(RustyUi.Toolbar(ViewButton(row), RustyUi.Badge(row.Scope)));
                var values = ValuePair(baseline ? "On opening" : "Previous check", "Now", item.Before, item.Now);
                changes.Children.Add(Card(RustyUi.Pair(block, values, 620, .55)));
            }
        }

        async Task OpenDeviceControls()
        {
            if (snapshot is not { CanElevate: true } || busy) return;
            if (!await ConfirmAsync("Open device controls as administrator?",
                "Windows will ask for permission to open a separate device-only review. No selections or paths are passed. No changes are applied on opening.", "Open device controls")) return;
            string exe = Path.Combine(AppContext.BaseDirectory, "Privacy.exe");
            if (!string.Equals(exe, Environment.ProcessPath, StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException("Open Privacy.exe directly to use device controls.");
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
            panel.Children.Add(data.Device
                ? RustyUi.Empty("\uE713", "Use a standard Privacy window for personal settings",
                    "This administrator window shows device policies only. Refresh with F5 after changing Windows settings.")
                : Hint("Shortcuts open a Windows Settings page, not an individual policy. Availability varies by edition and build. Refresh with F5 after making changes."));
            var topics = new List<FrameworkElement>();
            void Add(string title, string route, string detail)
            {
                var topic = new StackPanel { Spacing = 8, Children = { Subheading(title), Detail(detail) } };
                if (!data.Device)
                {
                    var open = ActionButton("Open in Settings", () => OpenSettings(route));
                    AutomationProperties.SetName(open, $"Open {title} in Windows Settings");
                    topic.Children.Add(open);
                }
                if (route == "feedback")
                {
                    var readings = RustyUi.Inset(ValuePair("Stored level", "Device policy", data.Reported, data.Policy));
                    readings.VerticalAlignment = VerticalAlignment.Center;
                    panel.Children.Add(Card(RustyUi.Pair(topic, readings, 620, 1.55)));
                }
                else topics.Add(Card(topic));
            }
            Add("Diagnostics & feedback", "feedback", "Turn off Send optional diagnostic data to limit reporting. Required data remains on Home and Pro. Review sample sharing or request deletion of previously collected data separately.");
            Add("General privacy", "general", "Review the advertising ID and personalized offers. Depending on the Windows build, look under Recommendations & offers or Diagnostics & feedback.");
            Add("Inking & typing personalization", "inking", "Manage the local dictionary. This is separate from sharing samples.");
            Add("Speech", "speech", "Review online recognition. Turning it off may affect voice typing.");
            Add("Activity history", "activity", "Inspect local activity history. This is separate from diagnostic reporting.");
            panel.Children.Add(RustyUi.Tiles(topics, 290, 2));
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
                $"{edits}\n\nRestore your changes with My changes before removing Privacy. Forget record removes only a stale restore entry. You may need to sign out or restart.", "Apply changes");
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
                panel.Children.Add(RustyUi.Empty(data.Verified ? "\uE73E" : "\uE7BA",
                    data.Verified ? "Verification complete" : "Check the latest readings", data.Outcome));
            if (data.Pending.Length == 0)
            {
                panel.Children.Add(RustyUi.Empty("\uE9D5", "No pending changes",
                    "Select an available action in a setting to review it here. Use My changes in its section to find restore records."));
                return;
            }
            panel.Children.Add(Subheading($"{data.Pending.Length} pending {(data.Pending.Length == 1 ? "change" : "changes")}  ·  {(data.Device ? "All accounts" : "My account")}"));
            panel.Children.Add(Hint(data.Device
                ? "These policies affect every account. They can lock related switches until restored."
                : "Changes affect this Windows account. Restoring an advertising preference does not recover its former ID."));
            foreach (var edit in data.Pending)
            {
                var item = data.Rows.Single(r => r.Id == edit.Id);
                var block = new StackPanel { Spacing = 8 };
                var remove = ActionButton("Remove", () => Run(new { op = "unstage", id = item.Id }));
                AutomationProperties.SetName(remove, $"Remove {item.Title} from pending changes");
                block.Children.Add(Row(RustyUi.Badge(edit.Action), Subheading(item.Title), remove));
                if (!edit.Forget)
                {
                    block.Children.Add(RustyUi.Inset(ValuePair("Before", "If applied", edit.Before, edit.After)));
                    var path = Hint(item.Path);
                    path.IsTextSelectionEnabled = true;
                    block.Children.Add(path);
                }
                block.Children.Add(Detail(edit.Note));
                panel.Children.Add(Card(block));
            }
            var clear = ActionButton("Clear pending", async () =>
            {
                if (await ConfirmAsync("Clear all pending choices?", "This does not undo earlier changes or remove the checklist.", "Clear pending"))
                    await Run(new { op = "unstage" });
            });
            panel.Children.Add(RustyUi.Toolbar(ActionButton("Continue to confirmation…", ConfirmChanges, true), clear));
        }

        Border Setting(Snapshot data, Reading item, bool checklist)
        {
            var toggle = ActionButton(item.Selected ? "Remove from checklist" : "Add to checklist",
                () => Run(new { op = "mark", id = item.Id, selected = !item.Selected }));
            AutomationProperties.SetName(toggle, $"{toggle.Content}: {item.Title}");
            var name = Identity(item, data.Baseline.Any(change => change.Id == item.Id));
            var title = Row(RustyUi.Badge(item.Priority), name, toggle);
            var reading = new StackPanel { Spacing = 7, Children = {
                Detail(item.ReadingText), Hint(item.Note)
            }};
            if (item.Detail != item.Note) reading.Children.Add(Detail(item.Detail));
            if (!checklist)
            {
                if (item.Reason != null) reading.Children.Add(Hint(item.Reason));
                if (item.Options.Length > 0)
                {
                    if (item.Options.Any(o => o.Key == "forget"))
                        reading.Children.Add(Detail("The setting changed outside Privacy. Forgetting the record does not restore the setting."));
                    reading.Children.Add(Hint("Select an action to stage it for review. Select it again to remove it."));
                    var options = RustyUi.Toolbar();
                    foreach (var option in item.Options)
                    {
                        var choice = ActionButton(option.Active ? $"{option.Label}  ·  Pending" : option.Label,
                            () => Run(new { op = "choose", checks = data.Checks, id = item.Id, key = option.Key }), option.Active);
                        AutomationProperties.SetName(choice, $"{choice.Content}: {item.Title}");
                        options.Children.Add(choice);
                    }
                    reading.Children.Add(options);
                }
            }
            else reading.Children.Add(ViewButton(item));
            var guide = new StackPanel { Spacing = 7, Children = {
                Hint("Settings  ›  Privacy & security"), Subheading(item.Page), Detail(item.Hint)
            }};
            if (!data.Device)
            {
                var open = ActionButton("Open in Settings", () => OpenSettings(item.Route));
                AutomationProperties.SetName(open, $"Open {item.Page} for {item.Title}");
                guide.Children.Add(open);
            }
            return Card(new StackPanel { Spacing = 10, Children = {
                title, RustyUi.Pair(reading, RustyUi.Inset(guide), 603, 1.15), Evidence(item, data)
            }});
        }

        void Review(Snapshot data, StackPanel panel)
        {
            PendingChanges(data, panel);
            if (data.Selected == 0)
            {
                panel.Children.Add(RustyUi.Empty("\uE9F5", "Checklist is empty",
                    "Use Add to checklist beside a setting to keep a temporary reference here. The checklist never changes Windows."));
                panel.Children.Add(ActionButton("Browse settings", () => { GoTo(0); return Task.CompletedTask; }));
                return;
            }
            var clear = ActionButton("Clear checklist", async () =>
            {
                if (await ConfirmAsync("Clear the checklist?", "Only this window’s review list will be cleared.", "Clear"))
                    await Run(new { op = "clear" });
            });
            panel.Children.Add(RustyUi.Toolbar(Subheading($"{data.Selected} on the checklist"), clear));
            panel.Children.Add(Hint("For reference only. Checklist entries are never applied. Removing a check does not undo Windows changes."));
            foreach (var item in data.Rows.Where(item => item.Selected))
                panel.Children.Add(Setting(data, item, true));
        }

        void Section(Snapshot data, StackPanel panel)
        {
            int index = page - 1;
            bool device = page == 1;
            sectionTools[index].Visibility = ShowIf(focused == null && !(data.Device && !device));
            mine[index].Visibility = ShowIf(data.Portable);
            if (data.Device && !device)
            {
                panel.Children.Add(RustyUi.Empty("\uE77B", "Account controls are unavailable here",
                    "This administrator window is for device policies only. Open Privacy normally to review your account."));
                panel.Children.Add(ActionButton("View diagnostics", () => { GoTo(1); return Task.CompletedTask; }));
                return;
            }
            Task ShowAll()
            {
                focused = null;
                mine[index].IsChecked = false;
                if (sectionQuery[index].Text.Length != 0) sectionQuery[index].Text = "";
                else Render();
                views[index + 1].ChangeView(null, 0, null, true);
                return Task.CompletedTask;
            }
            var text = new StackPanel { Spacing = 5, Children = {
                Detail(data.Mode), Hint(device
                    ? "Device policies apply across accounts. No policy does not mean reporting is off."
                    : "These preferences apply to this Windows account. Offers and advertising ID do not set the diagnostic level.")
            }};
            var actions = RustyUi.Toolbar();
            if (focused != null)
            {
                actions.Children.Add(ActionButton("Show all", ShowAll));
                actions.Children.Add(ActionButton("Back to overview", () => { GoTo(0); return Task.CompletedTask; }));
            }
            if (device && data.CanElevate)
                actions.Children.Add(ActionButton("Open device controls as admin…", OpenDeviceControls));
            panel.Children.Add(RustyUi.Inset(actions.Children.Count == 0 ? text : RustyUi.Pair(text, actions, 658, 1.2)));
            bool recorded = data.Portable && mine[index].IsChecked == true;
            var entries = data.Rows.Where(item => item.Scope == (device ? "Device" : "My account") &&
                (focused != null ? focused == item.Id : (!recorded || item.Recorded)
                    && Contains(item, sectionQuery[index].Text.Trim()))).ToArray();
            if (entries.Length == 0)
            {
                panel.Children.Add(RustyUi.Empty("\uE721", recorded ? "No matching restore records" : "No matching settings",
                    recorded ? "My changes lists only controls with a saved restore record. Show all to see the full section."
                        : "Try part of a setting name, value or Windows Settings page."));
                if (focused == null) panel.Children.Add(ActionButton("Show all", ShowAll));
            }
            foreach (var item in entries) panel.Children.Add(Setting(data, item, false));
        }

        void Render()
        {
            var panel = page switch { 0 => summary, 1 or 2 => sectionRows[page - 1], 4 => changes, _ => sections[page] };
            panel.Children.Clear();
            if (snapshot is not Snapshot data)
            {
                panel.Children.Add(busy
                    ? RustyUi.Empty("\uE895", "Checking local readings", "Reading Windows privacy preferences and device policies…")
                    : RustyUi.Empty("\uE7BA", "No readings available", "Refresh with F5 to check Windows again."));
                return;
            }
            search.Visibility = comparisonTools.Visibility = readingCount.Visibility = Visibility.Visible;
            if (page == 0) Overview(data);
            else if (page == 3) Review(data, panel);
            else if (page == 4) ShowChanges();
            else if (page == 5) Guide(data, panel);
            else Section(data, panel);
        }

        async Task Run(object request, bool refresh = false)
        {
            if (busy) { Notify("A check is already in progress."); return; }
            busy = true;
            foreach (var (ring, _) in headers)
            {
                ring.Visibility = Visibility.Visible;
                ring.IsActive = true;
            }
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
                foreach (var (_, review) in headers)
                {
                    review.Content = $"Review ({data.Selected + data.Pending.Length})";
                    string detail = $"Review: {data.Selected} on the checklist, {data.Pending.Length} pending changes";
                    AutomationProperties.SetName(review, detail);
                    ToolTipService.SetToolTip(review, detail);
                }
                if (startDevice) GoTo(1);
            }
            finally
            {
                busy = false;
                foreach (var (ring, _) in headers)
                {
                    ring.IsActive = false;
                    ring.Visibility = Visibility.Collapsed;
                }
                Render();
            }
        }

        Task Refresh() => Run(new { op = "refresh" }, true);

        void Register(int index, string name, string glyph)
        {
            var ring = new ProgressRing { Width = 22, Height = 22, Margin = new(0, 5, 0, 0),
                IsActive = false, Visibility = Visibility.Collapsed };
            AutomationProperties.SetName(ring, "Checking settings");
            var review = ActionButton("Review (0)", () => { GoTo(3); return Task.CompletedTask; });
            headers.Add((ring, review));
            var bar = RustyUi.Toolbar(ring);
            if (index != 3) bar.Children.Add(review);
            bar.Children.Add(ActionButton("Refresh", Refresh, true));
            AddPage(name, glyph, WithTools(views[index], tools[index]), () =>
            {
                if (page != index && page is 1 or 2) focused = null;
                page = index;
                if (snapshot == null && !busy) return Refresh();
                Render();
                return Task.CompletedTask;
            }, bar);
        }

        void FilterReadings()
        {
            ShowMatches();
            views[0].ChangeView(null, 0, null, true);
        }
        query.TextChanged += (_, _) => FilterReadings();
        filter.SelectionChanged += (_, _) => FilterReadings();
        order.SelectionChanged += (_, _) => FilterReadings();
        comparison.SelectionChanged += (_, _) =>
        {
            ShowChanges();
            views[4].ChangeView(null, 0, null, true);
        };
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
