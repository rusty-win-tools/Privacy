mod changes;
#[path = r"..\..\..\src\controls.rs"]
pub mod controls;
#[path = r"..\..\..\src\dashboard.rs"]
pub mod dashboard;
pub use changes::apply;

use anyhow::{Context, Result, ensure};
use controls::{CONTROLS, Control, DATA, DIAGNOSTICS, Reading, Scope, System};
use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{APPMODEL_ERROR_NO_PACKAGE, WIN32_ERROR},
    Management::MobileDeviceManagementRegistration::IsDeviceRegisteredWithManagement,
    NetworkManagement::NetManagement::*,
    Storage::Packaging::Appx::GetCurrentPackageFullName,
    UI::Shell::IsUserAnAdmin,
};
use winreg::{
    HKCU, HKLM, RegKey,
    enums::{KEY_QUERY_VALUE, KEY_WOW64_64KEY},
    transaction::Transaction,
};

const RECORDS: &str = r"Software\Rusty\Privacy.WinUI\ChangesV1";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    SettingsOnly,
    Account,
    Device,
}

impl Access {
    pub fn from_status(status: WIN32_ERROR, admin: bool) -> Self {
        if status != APPMODEL_ERROR_NO_PACKAGE {
            Self::SettingsOnly
        } else if admin {
            Self::Device
        } else {
            Self::Account
        }
    }

    fn current() -> Self {
        let mut length = 0;
        let status = unsafe { GetCurrentPackageFullName(&mut length, null_mut()) };
        Self::from_status(status, unsafe { IsUserAnAdmin() != 0 })
    }

    pub fn allows(self, scope: Scope) -> bool {
        matches!(
            (self, scope),
            (Self::Account, Scope::User) | (Self::Device, Scope::Device)
        )
    }
}

pub enum Review {
    Checklist(()),
    Portable,
}

pub struct Snapshot {
    pub access: Access,
    pub system: Result<System, String>,
    pub reported_level: Result<Option<u32>, String>,
    pub readings: Vec<Result<Reading, String>>,
}

// Query the local machine only. Do not retain domain, account or tenant details.
fn managed() -> Result<bool> {
    let mut registered = 0;
    let mut status = 0;
    let mut name = null_mut();
    let mut join = null_mut();
    unsafe {
        ensure!(
            IsDeviceRegisteredWithManagement(&mut registered, 0, null_mut()) >= 0,
            "Could not check device management."
        );
        if registered != 0 {
            return Ok(true);
        }
        let result = NetGetJoinInformation(null(), &mut name, &mut status);
        if !name.is_null() {
            NetApiBufferFree(name.cast());
        }
        ensure!(
            result == 0 && status != NetSetupUnknownStatus,
            "Domain status unavailable."
        );
        if status == NetSetupDomainName {
            return Ok(true);
        }
        let hr = NetGetAadJoinInformation(null(), &mut join);
        let joined = !join.is_null() && (*join).joinType == DSREG_DEVICE_JOIN;
        if !join.is_null() {
            NetFreeAadJoinInformation(join);
        }
        ensure!(hr >= 0, "Work or school enrollment status unavailable.");
        Ok(joined)
    }
}

fn system() -> Result<System> {
    let os = HKLM.open_subkey_with_flags(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        KEY_QUERY_VALUE | KEY_WOW64_64KEY,
    )?;
    Ok(System {
        edition: os.get_value("EditionID")?,
        build: os.get_value::<String, _>("CurrentBuildNumber")?.parse()?,
        managed: managed()?,
    })
}

fn root(scope: Scope) -> &'static RegKey {
    match scope {
        Scope::Device => HKLM,
        Scope::User => HKCU,
    }
}

fn dword(tx: Option<&Transaction>, scope: Scope, path: &str, name: &str) -> Result<Option<u32>> {
    let flags = KEY_QUERY_VALUE | KEY_WOW64_64KEY;
    let key = match tx {
        Some(tx) => root(scope).open_subkey_transacted_with_flags(path, tx, flags),
        None => root(scope).open_subkey_with_flags(path, flags),
    };
    match key.and_then(|k| k.get_value(name)) {
        Ok(n) => Ok(Some(n)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).context("Windows value unavailable"),
    }
}

fn read(control: &Control, access: Access, tx: Option<&Transaction>) -> Result<Reading> {
    ensure!(
        access != Access::Device || control.scope == Scope::Device,
        "Use a standard window to review your account."
    );
    let guarded = if let Some((path, name)) = control.guard {
        dword(tx, Scope::Device, path, name)?.is_some()
            || dword(tx, Scope::User, path, name)?.is_some()
    } else {
        control.name == DIAGNOSTICS && dword(tx, Scope::User, DATA, DIAGNOSTICS)?.is_some()
    };
    Ok(Reading {
        value: dword(tx, control.scope, control.path, control.name)?,
        guarded,
        receipt: if access == Access::SettingsOnly {
            None
        } else {
            dword(tx, control.scope, RECORDS, control.receipt_name())?
        },
    })
}

pub const STORED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection";

impl Snapshot {
    pub fn collect() -> Self {
        let access = Access::current();
        Self {
            access,
            system: system().map_err(|e| format!("{e:#}")),
            reported_level: dword(None, Scope::Device, STORED, DIAGNOSTICS)
                .map_err(|e| format!("{e:#}")),
            readings: CONTROLS
                .iter()
                .map(|c| read(c, access, None).map_err(|e| format!("{e:#}")))
                .collect(),
        }
    }
}
