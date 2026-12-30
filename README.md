![Rusty Privacy](docs/images/banner.svg)

# Rusty Privacy

Review optional Windows telemetry on a Windows 10 or 11 PC. The **Microsoft
Store** version opens Windows Settings for changes. The **portable ZIP**
also offers direct controls. Opening Privacy does not change any settings.
The app does not block network endpoints, disable services, remove logs,
change Defender or Windows Update, or configure other apps.

[Windows releases](https://github.com/rusty-win-tools/Privacy/releases/latest)

## Review your settings

**Diagnostics** shows the stored diagnostic level and configured policy
limits, not measured uploads. **No policy** means Windows Settings decides,
not that collection is off. **My account** shows individual preferences.
Press **F5** to refresh after using another window. **Ctrl+F** searches
the current list. **Ctrl+B** toggles the sidebar.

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
under `%LOCALAPPDATA%\Privacy`. No account, background service, network request,
analytics or history of your activity is needed.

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
