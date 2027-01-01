<p align="center"><img src="docs/images/banner.svg" width="100%" alt="Rusty Privacy: Choose which optional Windows diagnostic data to share"></p>
<h1 align="center"><img src="docs/images/icon.svg" width="40" height="40" align="middle" alt=""> Rusty Privacy</h1>
<p align="center">
  <a href="https://github.com/rusty-win-tools/Privacy/actions/workflows/windows.yml"><img src="https://github.com/rusty-win-tools/Privacy/actions/workflows/windows.yml/badge.svg?branch=main" alt="Windows CI and release"></a>
  <a href="https://github.com/rusty-win-tools/Privacy/actions/workflows/security.yml"><img src="https://github.com/rusty-win-tools/Privacy/actions/workflows/security.yml/badge.svg?branch=main" alt="Repository security"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>
<p align="center"><a href="#windows-downloads">Install</a> &middot; <a href="#review-your-settings">Review your settings</a> &middot; <a href="#support-and-build">Build</a> &middot; <a href="https://github.com/rusty-win-tools/Privacy/blob/main/docs/images/icon.ico?raw=true">Windows icon</a></p>

Review optional Windows telemetry on a Windows 10 or 11 PC. The **Microsoft
Store** version opens Windows Settings for changes. The **MSI and portable ZIP**
also offer direct controls. Opening Privacy does not change any settings.
The app does not block network endpoints, disable services, remove logs,
change Defender or Windows Update, or configure other apps.

## Windows downloads

Choose the download that matches **Settings > System > About > System type**. No GitHub account is required.

| Your PC | Installer | Portable |
| --- | --- | --- |
| Intel or AMD (x64) | [Install x64](https://github.com/rusty-win-tools/Privacy/releases/latest/download/Privacy-windows-x64.msi) | [x64 ZIP](https://github.com/rusty-win-tools/Privacy/releases/latest/download/Privacy-windows-x64.zip) |
| Windows on Arm (ARM64) | [Install ARM64](https://github.com/rusty-win-tools/Privacy/releases/latest/download/Privacy-windows-arm64.msi) | [ARM64 ZIP](https://github.com/rusty-win-tools/Privacy/releases/latest/download/Privacy-windows-arm64.zip) |

- **Installer:** Close the app before updating. Run the MSI, then open **Rusty Privacy** from Start. It installs for your account only. Uninstall in **Settings > Apps** without removing your data or portable copies.
- **Portable:** Extract the **entire ZIP** into a new folder and run `Privacy.exe`. Keep `rusty-privacy-engine.exe`, the runtime, resources and subfolders together.

Both formats contain the WinUI 3 app, its local Rust engine, .NET and the Windows App SDK.
`Privacy.exe` alone is not a portable copy. To check the download in PowerShell, run
`Get-FileHash .\Privacy-windows-x64.msi -Algorithm SHA256`, replacing the filename with your MSI or ZIP.
Compare the hash with the entry in [SHA256SUMS.txt](https://github.com/rusty-win-tools/Privacy/releases/latest/download/SHA256SUMS.txt) from the same release.

## Review your settings

Start on **Overview**. Compare the stored diagnostic level with the device
policy, then check personalization and inking and typing samples. Offers
and the advertising ID are account preferences, not diagnostic levels.
Sharing samples also requires optional diagnostics. Device policies apply
across accounts. These are stored readings, not a privacy score or a
measurement of what was sent.

- **Review first** highlights optional diagnostics and enabled account
  preferences. **Verify** flags readings to confirm in Windows, including
  missing preferences, unfamiliar values and possible policy overrides.
  **All** also shows other readings, including policies that aren't set.
- Expand **Why this matters** for context. Choose **View** beside a setting
  to see that exact control, its Windows Settings shortcut and any available
  actions. This doesn't select a change, request elevation or open Settings.
  **Show all** returns to the full section; **Back to overview** returns
  to the dashboard.
- After a change, press **F5** or choose **Refresh**. **Since opening**
  compares the latest readings with the first check in this window.
  **Last check** compares the two most recent checks, including rechecks
  after portable changes. A return to the opening value clears that item
  from **Since opening**. Comparisons include availability and policy flags;
  they don't identify who changed a setting. They stay in memory only.

**Diagnostics** shows the stored diagnostic level and configured policy
limits, not measured uploads. **No policy** means Windows Settings decides,
not that collection is off. **My account** shows individual preferences.
**Ctrl+F** searches the full list. **Ctrl+B** toggles the sidebar.

The **Windows Settings** guide opens the relevant pages. In **Diagnostics
& feedback**, switch off **Send optional diagnostic data** to limit reporting.
Required Windows data still applies on Home and Pro. Windows offers a
separate control here for deleting previously collected diagnostic data.

### Microsoft Store (MSIX)

Open the Windows Settings page beside a setting, or choose **Add to review**
to make a checklist across both sections. **Review** shows the latest readings
and shortcuts for those items. Adding, removing or clearing items does not
change Windows. The list disappears when you close Privacy.

Make changes yourself in Windows Settings. For example, check **Diagnostics
& feedback** for sharing inking and typing samples, and **General** or
**Recommendations & offers** for the advertising ID. Some device policies,
such as limits on crash dumps, have no separate switch. The shortcut opens
the related page, not a policy editor. Ask your organization about locked or
missing options on a managed PC.

The packaged app does not edit the registry, access portable restore records
or request administrator privileges. Both versions use the same executable.
Only when Windows confirms the process has **no package identity** are
portable controls available. If the check fails, Privacy stays read-only.

### Portable ZIP

Extract the ZIP and start `Privacy.exe` normally.

- **My account** lets you turn off personalized offers (tailored experiences),
  the advertising ID and samples for improving inking and typing. The first
  two affect personalization, not the diagnostic collection level.
- **Open device controls as admin** opens a separate device-only window via
  Windows UAC. Approving the prompt does **not** apply changes. Choose the
  limits you want there; device policies affect all users. The app does not
  pass a file, registry path or commands to the administrator window.
- Select a choice again to deselect it. **Review** shows the original and
  proposed values and their scope. Remove unwanted entries, then choose
  **Continue** and **Apply changes**. Windows may need a sign-out or restart.

| Device control | Effect |
| --- | --- |
| Optional diagnostic data | Cap at required data. Enterprise and Education also offer Windows diagnostic data off. Connected services may still communicate. |
| Additional diagnostic logs | Block extra diagnostic log uploads on Windows 11. |
| Full crash dumps | Limit Windows 11 to kernel mini dumps and user-mode triage dumps, not zero reports. |
| Device name | Explicitly exclude the PC name, which Windows normally does by default. |
| Inking and typing samples | Prevent sharing samples for language recognition across accounts. |
| Feedback requests | Stop feedback prompts, not diagnostic collection. |

### Restore a portable change

In the same section and account, select **My changes**, choose **Restore**
beside the setting and confirm the review. This restores the prior DWORD
or removes the value if it was previously absent. For a device setting,
return to the administrator window. Restore changes before removing the app;
deleting an EXE does not reset Windows preferences. Restoring the advertising
ID preference does not recover an old identifier.

Privacy won't replace pre-existing device policies. Detected domain, Entra
device joins and MDM enrollment make controls read-only. If a value changes
outside the app, Privacy won't overwrite it on restore. **Forget record**
discards only the obsolete restore record. Changes use a Windows registry
transaction with a preflight check and readback. If transactions are unavailable,
use Windows Settings. Values are not an audit of traffic or every applicable
organizational rule. User preferences can vary by build; check the matching
Settings page if a switch is unavailable or Windows resets it.

The **Windows value** disclosure lists each registry location. Restore records
are local DWORDs under `Software\Rusty\Privacy\ChangesV1` in HKCU for account
preferences and HKLM for device policies. Appearance and session locks live
under `%LOCALAPPDATA%\Rusty\Privacy.WinUI`. No account, background service, network request,
analytics or history of your activity is needed.

## App updates

**App updates > Check for updates** compares this copy with the latest stable release on GitHub.
Turn on **Check automatically** for daily checks while the app is open and an in-app notice for each new version.
Checks are optional and off by default. They request only this app's public release address, never upload
your files or install anything. Check preferences and results are saved locally.

## Worksets and offline guide

Open **Worksets** from the sidebar or press **Ctrl+Alt+J**. Search page names,
saved worksets and the built-in guide. Press Enter to open the first matching page.
Choose **Build**, add pages in the order you use them, rearrange the steps and
save a named workset. Reopen it under **Saved** and choose a step to go there.
Press **Ctrl+Alt+J** again to pick up at the next step. A step changes the view;
it never automatically runs a command. Up to 24 worksets are stored locally in
`worksets.txt` alongside appearance settings.

## WinUI 3 and local builds

The Windows downloads use WinUI 3 and a local Rust engine. Settings and
Worksets live in `%LOCALAPPDATA%\Rusty\Privacy.WinUI`, separate from the classic app.

For a framework-dependent build, use the .NET 10 SDK, Windows App Runtime 2, stable Rust
for MSVC, Visual C++ tools and the Windows SDK:

```powershell
dotnet build .\winui\RustyPrivacy.csproj -c Release -r win-x64 -p:Platform=x64
cargo test --locked --release --manifest-path .\winui\engine\Cargo.toml
```

Open `Privacy.exe` in the build output. Keep `rusty-privacy-engine.exe` and
the other output files beside it. Press **Ctrl+Alt+J** for Worksets and help.

For a self-contained build, run `.\release.ps1` from the repository root.
It checks the Rust engine, publishes the WinUI project and verifies the ZIP
under `dist`. The root Cargo project also contains the classic interface.
GitHub Actions builds x64 and ARM64, checks the installers against the ZIPs,
and publishes both formats and checksums only for the PR merge at the tip of `main`.

## Support and build

The portable version requires Windows 10 version 1803 or later. The Store
package requires Windows 10 version 1809 (build 17763) or later. Both support
Windows 11. Direct device policy changes are only available in the portable
version on supported Pro, Enterprise and Education desktop editions. See
[Windows diagnostic data levels](https://learn.microsoft.com/en-us/windows/privacy/configure-windows-diagnostic-data-in-your-organization)
and [Microsoft's inking and typing policy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-textinput#allowlinguisticdatacollection).

Use stable Rust MSVC, the Windows SDK, Visual Studio C++ tools and PowerShell 7.
Run `.\release.ps1` for the native package in `dist`; use `-Architecture arm64`
with the matching target and libraries. `cargo test --locked` uses simulated
settings. `cargo test --locked native_ -- --ignored` additionally checks read-only
Windows API access and a rolled-back test key, not real privacy changes.

### Build the Windows installer

From the repository root in PowerShell 7.3 or later, with the .NET 10 SDK:

```powershell
.\release.ps1 -Architecture x64
.\installer\build.ps1 -Architecture x64
```

Use `arm64` in both commands for Windows on Arm. The installer script restores WiX 5.0.2
in a temporary folder and checks every installed file against the ZIP before writing
the MSI to `dist`.
