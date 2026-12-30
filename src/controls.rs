use anyhow::{Result, bail, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    User,
    Device,
}

impl Scope {
    pub fn hive(self) -> &'static str {
        match self {
            Self::User => "HKCU",
            Self::Device => "HKLM",
        }
    }
}

pub const DATA: &str = r"Software\Policies\Microsoft\Windows\DataCollection";
const INPUT: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\TextInput";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Feedback,
    General,
    Inking,
    Speech,
    Activity,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Self::Feedback => "Diagnostics & feedback",
            Self::General => "General privacy",
            Self::Inking => "Inking & typing personalization",
            Self::Speech => "Speech",
            Self::Activity => "Activity history",
        }
    }
}

pub enum Settings {
    Feedback(&'static str),
    General(&'static str),
    Offers,
}

impl Settings {
    pub fn destination(&self, system: Option<&System>) -> (Page, &'static str) {
        match self {
            Self::Feedback(hint) => (Page::Feedback, hint),
            Self::General(hint) => (Page::General, hint),
            Self::Offers if system.is_some_and(|s| s.build >= 26100) => (
                Page::General,
                "Look for Personalized offers under Recommendations & offers. On some builds, look for Tailored experiences in Diagnostics & feedback. This affects tips, not collection.",
            ),
            Self::Offers => (
                Page::Feedback,
                "Look for Tailored experiences. On newer builds, check Personalized offers under Recommendations & offers. This affects tips, not collection.",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Level,
    Logs,
    Dumps,
    DeviceName,
    Samples,
    Prompts,
    Offers,
    AdvertisingId,
}

pub struct Control {
    pub title: &'static str,
    pub topic: Topic,
    pub detail: &'static str,
    pub settings: Settings,
    pub action: &'static str,
    pub scope: Scope,
    pub path: &'static str,
    pub name: &'static str,
    pub guard: Option<(&'static str, &'static str)>,
    pub target: u32,
    pub minimum: u32,
}

pub const DIAGNOSTICS: &str = "AllowTelemetry";
pub static CONTROLS: &[Control] = &[
    Control {
        title: "Optional diagnostic data",
        topic: Topic::Level,
        detail: "Limit Windows to required diagnostics. Excludes optional app usage, browsing and enhanced error details. Does not control Edge or other apps' own data.",
        settings: Settings::Feedback(
            "Turn off Send optional diagnostic data in Windows Settings to limit usage and error details. Required data still applies on Home and Pro.",
        ),
        action: "Required only",
        scope: Scope::Device,
        path: DATA,
        name: DIAGNOSTICS,
        guard: None,
        target: 1,
        minimum: 17134,
    },
    Control {
        title: "Additional diagnostic logs",
        topic: Topic::Logs,
        detail: "Prevent Windows from sending additional troubleshooting logs, even when optional diagnostics are enabled. Local logs are not deleted.",
        settings: Settings::Feedback(
            "There is no separate switch for this Windows 11 log upload policy. Review Send optional diagnostic data instead. Local logs are not deleted.",
        ),
        action: "Block upload",
        scope: Scope::Device,
        path: DATA,
        name: "LimitDiagnosticLogCollection",
        guard: None,
        target: 1,
        minimum: 22000,
    },
    Control {
        title: "Full crash dumps",
        topic: Topic::Dumps,
        detail: "Restrict crash reports to kernel mini dumps and user-mode triage dumps. This limits memory content but does not stop all error reports.",
        settings: Settings::Feedback(
            "Crash dumps can include memory contents. There is no separate switch for this Windows 11 dump policy. Check Send optional diagnostic data for related reporting.",
        ),
        action: "Limit dumps",
        scope: Scope::Device,
        path: DATA,
        name: "LimitDumpCollection",
        guard: None,
        target: 1,
        minimum: 22000,
    },
    Control {
        title: "Device name in diagnostics",
        topic: Topic::DeviceName,
        detail: "Exclude this computer's name from Windows diagnostic data. Windows normally excludes it already. Other device identifiers may still be sent.",
        settings: Settings::Feedback(
            "Windows normally excludes the PC name. There is no separate switch for this policy. Review the diagnostic data level; other identifiers may still be sent.",
        ),
        action: "Exclude name",
        scope: Scope::Device,
        path: DATA,
        name: "AllowDeviceNameInTelemetry",
        guard: None,
        target: 0,
        minimum: 17134,
    },
    Control {
        title: "Inking and typing samples",
        topic: Topic::Samples,
        detail: "Prevent sending writing and typing samples to improve Microsoft's language recognition. Does not turn off your keyboard or pen.",
        settings: Settings::Feedback(
            "There is no all-accounts switch for this policy. Check Improve inking & typing for your account. Sharing samples is separate from your local dictionary.",
        ),
        action: "Stop sharing",
        scope: Scope::Device,
        path: INPUT,
        name: "AllowLinguisticDataCollection",
        guard: None,
        target: 0,
        minimum: 17134,
    },
    Control {
        title: "Feedback requests",
        topic: Topic::Prompts,
        detail: "Stop Windows asking for feedback. This only affects prompts, not data collection or reports you choose to send.",
        settings: Settings::Feedback(
            "Under Feedback frequency, choose Never if available to stop prompts. This does not turn off diagnostic reporting or set a device policy.",
        ),
        action: "Stop prompts",
        scope: Scope::Device,
        path: DATA,
        name: "DoNotShowFeedbackNotifications",
        guard: None,
        target: 1,
        minimum: 17134,
    },
    Control {
        title: "Personalized offers",
        topic: Topic::Offers,
        detail: "Turn off the account preference to use diagnostic data for tips and recommendations. Also called Tailored experiences. Collection itself is separate.",
        settings: Settings::Offers,
        action: "Turn off",
        scope: Scope::User,
        path: r"Software\Microsoft\Windows\CurrentVersion\Privacy",
        name: "TailoredExperiencesWithDiagnosticDataEnabled",
        guard: Some((
            r"Software\Policies\Microsoft\Windows\CloudContent",
            "DisableTailoredExperiencesWithDiagnosticData",
        )),
        target: 0,
        minimum: 17134,
    },
    Control {
        title: "Advertising ID",
        topic: Topic::AdvertisingId,
        detail: "Turn off the Windows advertising ID for apps in this account. Ads may still appear. Turning it on again may generate a new ID.",
        settings: Settings::General(
            "Look for the advertising ID switch under General or Recommendations & offers. Ads may still appear. Turning it back on may generate a new ID.",
        ),
        action: "Turn off",
        scope: Scope::User,
        path: r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo",
        name: "Enabled",
        guard: Some((
            r"Software\Policies\Microsoft\Windows\AdvertisingInfo",
            "DisabledByGroupPolicy",
        )),
        target: 0,
        minimum: 17134,
    },
    Control {
        title: "Improve inking and typing",
        topic: Topic::Samples,
        detail: "Opt this account out of sending samples to improve language recognition. Only relevant if optional diagnostics are enabled.",
        settings: Settings::Feedback(
            "Check Improve inking & typing to control sharing samples for language recognition. This option depends on optional diagnostics, not keyboard or pen access.",
        ),
        action: "Turn off",
        scope: Scope::User,
        path: r"Software\Microsoft\Input\TIPC",
        name: "Enabled",
        guard: Some((INPUT, "AllowLinguisticDataCollection")),
        target: 0,
        minimum: 17134,
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct System {
    pub edition: String,
    pub build: u32,
    pub managed: bool,
}

impl System {
    pub fn allows_off(&self) -> bool {
        matches!(
            self.edition.as_str(),
            "Enterprise"
                | "EnterpriseN"
                | "EnterpriseS"
                | "EnterpriseSN"
                | "Education"
                | "EducationN"
        )
    }

    pub fn supports_policy(&self) -> bool {
        self.allows_off()
            || matches!(
                self.edition.as_str(),
                "Professional"
                    | "ProfessionalN"
                    | "ProfessionalWorkstation"
                    | "ProfessionalWorkstationN"
                    | "ProfessionalEducation"
                    | "ProfessionalEducationN"
            )
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Reading {
    pub value: Option<u32>,
    pub receipt: Option<u32>,
    pub guarded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Restrict,
    Off,
    Restore,
    Forget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    pub id: usize,
    pub before: Reading,
    pub after: Reading,
    pub choice: Choice,
}

impl Control {
    pub fn receipt_name(&self) -> &'static str {
        self.guard.map_or(self.name, |(_, name)| name)
    }

    pub fn label(&self, value: Option<u32>) -> String {
        match value {
            None if self.scope == Scope::User => "Windows default".into(),
            None => "No policy".into(),
            Some(n) if self.name == DIAGNOSTICS => match n {
                0 => "Off where supported".into(),
                1 => "Required only".into(),
                2 => "Enhanced (legacy)".into(),
                3 => "Optional allowed".into(),
                _ => format!("Unknown ({n})"),
            },
            Some(n) if self.scope == Scope::User && n <= 1 => {
                if n == 0 { "Off" } else { "On" }.into()
            }
            Some(n) if n == self.target => "Restricted".into(),
            Some(n) if n <= 1 => "Not restricted".into(),
            Some(n) => format!("Unknown ({n})"),
        }
    }

    pub fn button(&self, choice: Choice) -> &'static str {
        match choice {
            Choice::Restrict => self.action,
            Choice::Off => "Diagnostics off",
            Choice::Restore => "Restore",
            Choice::Forget => "Forget record",
        }
    }

    pub fn choices(&self, sys: &System, now: Reading) -> Result<&'static [Choice]> {
        use Choice::*;
        ensure!(
            !sys.managed,
            "This PC is managed. Use your organization's settings."
        );
        ensure!(!now.guarded, "An existing policy takes precedence.");
        if let Some(code) = now.receipt {
            let (last, _) = self.decode(code)?;
            return if now.value == Some(last) {
                Ok(&[Restore])
            } else {
                Ok(&[Forget])
            };
        }
        if self.scope == Scope::Device {
            ensure!(now.value.is_none(), "An existing policy is read-only.");
            ensure!(
                sys.supports_policy(),
                "Use Windows Settings on this edition."
            );
        } else {
            ensure!(
                now.value.is_none_or(|value| value <= 1),
                "Unknown preference. Check Windows Settings."
            );
            ensure!(now.value != Some(self.target), "Already off.");
        }
        ensure!(
            sys.build >= self.minimum,
            "Requires Windows build {} or newer.",
            self.minimum
        );
        if self.name == DIAGNOSTICS && sys.allows_off() {
            Ok(&[Restrict, Off])
        } else {
            Ok(&[Restrict])
        }
    }

    // A receipt stores the value written in the high byte, plus whether the
    // previous value was absent (0) or was an enabled user preference (1).
    fn decode(&self, code: u32) -> Result<(u32, Option<u32>)> {
        let target = code >> 8;
        ensure!(
            target == self.target || (self.name == DIAGNOSTICS && target == 0),
            "Unrecognized change record."
        );
        let original = match code & 255 {
            0 => None,
            1 if self.scope == Scope::User => Some(1),
            _ => bail!("Invalid original value in change record."),
        };
        Ok((target, original))
    }
}

impl Edit {
    pub fn plan(sys: &System, id: usize, before: Reading, choice: Choice) -> Result<Self> {
        let control = CONTROLS
            .get(id)
            .ok_or_else(|| anyhow::anyhow!("Unknown control"))?;
        ensure!(
            control.choices(sys, before)?.contains(&choice),
            "This option is not available. Refresh the list."
        );
        let (value, receipt) = match choice {
            Choice::Restore => {
                let (_, old) = control.decode(before.receipt.unwrap())?;
                (old, None)
            }
            Choice::Forget => (before.value, None),
            Choice::Restrict | Choice::Off => {
                let target = if choice == Choice::Off {
                    0
                } else {
                    control.target
                };
                (
                    Some(target),
                    Some((target << 8) | u32::from(before.value.is_some())),
                )
            }
        };
        Ok(Self {
            id,
            before,
            after: Reading {
                value,
                receipt,
                guarded: false,
            },
            choice,
        })
    }

    pub fn verify(&self, sys: &System, current: Reading) -> Result<()> {
        ensure!(
            current == self.before,
            "The setting changed outside Privacy. Refresh and review it again."
        );
        ensure!(
            *self == Self::plan(sys, self.id, current, self.choice)?,
            "The change is no longer available."
        );
        Ok(())
    }
}
