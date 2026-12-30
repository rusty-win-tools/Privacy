use crate::controls::{CONTROLS, Control, DATA, DIAGNOSTICS, Edit, Page, Reading, Scope, System};
use anyhow::{Context, Result, ensure};
use std::{
    io,
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
    sync::LazyLock,
};
use windows_sys::{
    Win32::{
        Foundation::{APPMODEL_ERROR_NO_PACKAGE, WIN32_ERROR},
        Management::MobileDeviceManagementRegistration::IsDeviceRegisteredWithManagement,
        NetworkManagement::NetManagement::*,
        Storage::Packaging::Appx::GetCurrentPackageFullName,
        UI::{
            Shell::{IsUserAnAdmin, ShellExecuteW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::w,
};
use winreg::{
    HKCU, HKLM, RegKey,
    enums::{KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_64KEY},
    transaction::Transaction,
};

const RECORDS: &str = r"Software\Rusty\Privacy\ChangesV1";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Access {
    SettingsOnly,
    Portable,
}

impl Access {
    pub fn from_package_status(status: WIN32_ERROR) -> Self {
        // A package normally reports an insufficient buffer on this size query.
        // Only an explicit absence of process identity permits direct changes.
        if status == APPMODEL_ERROR_NO_PACKAGE {
            Self::Portable
        } else {
            Self::SettingsOnly
        }
    }

    pub fn require_portable(self) -> Result<()> {
        ensure!(self == Self::Portable, "Make changes in Windows Settings.");
        Ok(())
    }
}

pub fn access() -> Access {
    static ACCESS: LazyLock<Access> = LazyLock::new(|| {
        let mut length = 0;
        Access::from_package_status(unsafe { GetCurrentPackageFullName(&mut length, null_mut()) })
    });
    *ACCESS
}

fn is_managed() -> Result<bool> {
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
        let code = NetGetJoinInformation(null(), &mut name, &mut status);
        if !name.is_null() {
            NetApiBufferFree(name.cast());
        }
        ensure!(
            code == 0 && status != NetSetupUnknownStatus,
            "Could not check domain membership."
        );
        if status == NetSetupDomainName {
            return Ok(true);
        }
        let hr = NetGetAadJoinInformation(null(), &mut join);
        let joined = !join.is_null() && (*join).joinType == DSREG_DEVICE_JOIN;
        if !join.is_null() {
            NetFreeAadJoinInformation(join);
        }
        ensure!(hr >= 0, "Could not check work or school enrollment.");
        Ok(joined)
    }
}

pub fn system() -> Result<System> {
    let os = HKLM.open_subkey_with_flags(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        KEY_QUERY_VALUE | KEY_WOW64_64KEY,
    )?;
    Ok(System {
        build: os.get_value::<String, _>("CurrentBuildNumber")?.parse()?,
        edition: os.get_value("EditionID")?,
        managed: is_managed()?,
    })
}

pub fn admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn device_window(hwnd: isize) -> Result<()> {
    access().require_portable()?;
    let exe = std::env::current_exe()?;
    let path: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
    let code = unsafe {
        ShellExecuteW(
            hwnd as _,
            w!("runas"),
            path.as_ptr(),
            w!("--device-review"),
            null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(
        code as isize > 32,
        "Device controls were not opened. No changes were made."
    );
    Ok(())
}

impl Page {
    pub fn open(self, hwnd: isize) -> Result<()> {
        let uri = match self {
            Self::Feedback => w!("ms-settings:privacy-feedback"),
            Self::General => w!("ms-settings:privacy-general"),
            Self::Inking => w!("ms-settings:privacy-speechtyping"),
            Self::Speech => w!("ms-settings:privacy-speech"),
            Self::Activity => w!("ms-settings:privacy-activityhistory"),
        };
        let code =
            unsafe { ShellExecuteW(hwnd as _, w!("open"), uri, null(), null(), SW_SHOWNORMAL) };
        ensure!(
            code as isize > 32,
            "Open Settings > Privacy & security (Privacy on Windows 10) directly on this build."
        );
        Ok(())
    }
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
        Some(t) => root(scope).open_subkey_transacted_with_flags(path, t, flags),
        None => root(scope).open_subkey_with_flags(path, flags),
    };
    match key.and_then(|key| key.get_value(name)) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("Cannot read {}\\{path}\\{name}", scope.hive())),
    }
}

pub fn diagnostic_preference() -> Result<Option<u32>> {
    dword(
        None,
        Scope::Device,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection",
        DIAGNOSTICS,
    )
}

pub fn read(control: &Control, tx: Option<&Transaction>) -> Result<Reading> {
    let guarded = if let Some((path, name)) = control.guard {
        dword(tx, Scope::Device, path, name)?.is_some()
            || dword(tx, Scope::User, path, name)?.is_some()
    } else if control.name == DIAGNOSTICS {
        dword(tx, Scope::User, DATA, DIAGNOSTICS)?.is_some()
    } else {
        false
    };
    Ok(Reading {
        value: dword(tx, control.scope, control.path, control.name)?,
        receipt: if access() == Access::Portable {
            dword(tx, control.scope, RECORDS, control.receipt_name())?
        } else {
            None
        },
        guarded,
    })
}

fn write(tx: &Transaction, scope: Scope, path: &str, name: &str, value: Option<u32>) -> Result<()> {
    access().require_portable()?;
    let flags = KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY;
    let (key, _) = root(scope).create_subkey_transacted_with_flags(path, tx, flags)?;
    if let Some(n) = value {
        key.set_value(name, &n)?;
    } else {
        key.delete_value(name)?;
    }
    Ok(())
}

pub fn apply(scope: Scope, expected: &System, edits: &[Edit]) -> Result<()> {
    access().require_portable()?;
    ensure!(!edits.is_empty(), "Select at least one change.");
    ensure!(
        scope == Scope::User || admin(),
        "Open device controls as an administrator."
    );
    let current = system()?;
    ensure!(
        &current == expected,
        "The device or management status changed. Refresh the list."
    );
    let tx = Transaction::new()
        .context("Windows registry transactions are unavailable. Use Windows Settings instead.")?;
    for edit in edits {
        let c = &CONTROLS[edit.id];
        ensure!(
            c.scope == scope,
            "Review account and device changes separately."
        );
        edit.verify(&current, read(c, Some(&tx))?)
            .context(c.title)?;
        if edit.before.value != edit.after.value {
            write(&tx, scope, c.path, c.name, edit.after.value).context(c.title)?;
        }
        write(&tx, scope, RECORDS, c.receipt_name(), edit.after.receipt)
            .context("Could not update the restore record")?;
        ensure!(
            read(c, Some(&tx))? == edit.after,
            "{} could not be verified. No changes committed.",
            c.title
        );
    }
    tx.commit()
        .context("Windows did not commit the selected changes")?;
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "exercises Windows registry transactions in a new, rolled-back test key"]
fn native_transaction() -> Result<()> {
    let path = format!(r"Software\Rusty\PrivacyFixture-{}", std::process::id());
    let scope = Scope::User;
    let tx = Transaction::new()?;
    ensure!(dword(None, scope, &path, "Sample")?.is_none());
    write(&tx, scope, &path, "Sample", Some(0))?;
    assert_eq!(dword(Some(&tx), scope, &path, "Sample")?, Some(0));
    write(&tx, scope, &path, "Sample", None)?;
    assert_eq!(dword(Some(&tx), scope, &path, "Sample")?, None);
    write(&tx, scope, &path, "Sample", Some(1))?;
    tx.rollback()?;
    assert_eq!(dword(None, scope, &path, "Sample")?, None);
    Ok(())
}
