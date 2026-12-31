use crate::{
    Access, CONTROLS, Control, RECORDS, Reading, Scope, System, controls::Edit, read, root, system,
};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;
use winreg::{
    enums::{KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_64KEY},
    transaction::Transaction,
};

trait Values {
    fn current(&self, control: &Control) -> Result<Reading>;
    fn stage(&mut self, control: &Control, edit: &Edit) -> Result<()>;
}

struct WindowsValues<'a> {
    tx: &'a Transaction,
    access: Access,
}

impl WindowsValues<'_> {
    fn write(&self, scope: Scope, path: &str, name: &str, value: Option<u32>) -> Result<()> {
        ensure!(self.access.allows(scope), "This section is read-only.");
        let flags = KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY;
        let (key, _) = root(scope).create_subkey_transacted_with_flags(path, self.tx, flags)?;
        if let Some(n) = value {
            key.set_value(name, &n)?;
        } else {
            key.delete_value(name)?;
        }
        Ok(())
    }
}

impl Values for WindowsValues<'_> {
    fn current(&self, control: &Control) -> Result<Reading> {
        read(control, self.access, Some(self.tx))
    }

    fn stage(&mut self, control: &Control, edit: &Edit) -> Result<()> {
        if edit.before.value != edit.after.value {
            self.write(control.scope, control.path, control.name, edit.after.value)?;
        }
        self.write(
            control.scope,
            RECORDS,
            control.receipt_name(),
            edit.after.receipt,
        )
        .context("Could not update the preview's restore record.")
    }
}

// No path, name or raw value is supplied by WinUI. Validate the entire set before
// staging any values and check the resulting settings and restore records together.
fn stage(
    store: &mut impl Values,
    access: Access,
    expected: &System,
    current: &System,
    edits: &[Edit],
) -> Result<()> {
    ensure!(
        current == expected && !current.managed,
        "Windows edition or management status changed. Refresh and review again."
    );
    ensure!(!edits.is_empty(), "Select at least one change.");
    let mut seen = BTreeSet::new();
    for edit in edits {
        let c = CONTROLS.get(edit.id).context("Unknown setting.")?;
        ensure!(
            access.allows(c.scope) && seen.insert(edit.id),
            "Review each setting once in the correct window."
        );
        edit.verify(current, store.current(c)?).context(c.title)?;
    }
    for edit in edits {
        let c = &CONTROLS[edit.id];
        store.stage(c, edit).context(c.title)?;
    }
    for edit in edits {
        let c = &CONTROLS[edit.id];
        ensure!(
            store.current(c)? == edit.after,
            "{} did not verify. Nothing was committed.",
            c.title
        );
    }
    Ok(())
}

pub fn apply(expected: &System, edits: &[Edit]) -> Result<()> {
    let access = Access::current();
    ensure!(access != Access::SettingsOnly, "Use Windows Settings.");
    let current = system()?;
    let tx = Transaction::new()
        .context("Registry transactions are unavailable. Use Windows Settings instead.")?;
    stage(
        &mut WindowsValues { tx: &tx, access },
        access,
        expected,
        &current,
        edits,
    )?;
    ensure!(
        Access::current() == access && system()? == current,
        "Access or device management changed. Nothing was committed."
    );
    tx.commit()
        .context("Windows did not commit these changes.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{Choice, Topic};
    use windows_sys::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER};

    struct Fake {
        readings: Vec<Reading>,
        attempts: usize,
        ignore: bool,
    }

    impl Values for Fake {
        fn current(&self, control: &Control) -> Result<Reading> {
            let id = CONTROLS
                .iter()
                .position(|c| std::ptr::eq(c, control))
                .unwrap();
            Ok(self.readings[id])
        }

        fn stage(&mut self, _: &Control, edit: &Edit) -> Result<()> {
            self.attempts += 1;
            if !self.ignore {
                self.readings[edit.id] = edit.after;
            }
            Ok(())
        }
    }

    fn fixture() -> (Fake, System, usize) {
        let id = CONTROLS
            .iter()
            .position(|c| c.topic == Topic::Offers)
            .unwrap();
        (
            Fake {
                readings: vec![Reading::default(); CONTROLS.len()],
                attempts: 0,
                ignore: false,
            },
            System {
                edition: "Professional".into(),
                build: 26100,
                managed: false,
            },
            id,
        )
    }

    #[test]
    fn packaged_unknown_managed_mixed_and_stale_reviews_never_stage_values() {
        let (mut fake, sys, id) = fixture();
        let account = Edit::plan(&sys, id, fake.readings[id], Choice::Restrict).unwrap();
        let device = Edit::plan(&sys, 0, fake.readings[0], Choice::Restrict).unwrap();
        for status in [0, ERROR_INSUFFICIENT_BUFFER, 5] {
            let access = Access::from_status(status, true);
            assert!(stage(&mut fake, access, &sys, &sys, &[device]).is_err());
        }
        let direct = Access::from_status(APPMODEL_ERROR_NO_PACKAGE, false);
        assert!(stage(&mut fake, direct, &sys, &sys, &[account, device]).is_err());
        assert!(stage(&mut fake, direct, &sys, &sys, &[account, account]).is_err());
        let managed = System {
            managed: true,
            ..sys.clone()
        };
        assert!(stage(&mut fake, direct, &sys, &managed, &[account]).is_err());
        fake.readings[id].guarded = true;
        assert!(stage(&mut fake, direct, &sys, &sys, &[account]).is_err());
        assert_eq!(fake.attempts, 0);
    }

    #[test]
    fn readback_is_required_and_restore_uses_original_presence() {
        for old in [None, Some(1)] {
            let (mut fake, sys, id) = fixture();
            fake.readings[id].value = old;
            let edit = Edit::plan(&sys, id, fake.readings[id], Choice::Restrict).unwrap();
            fake.ignore = true;
            assert!(stage(&mut fake, Access::Account, &sys, &sys, &[edit]).is_err());
            fake.ignore = false;
            stage(&mut fake, Access::Account, &sys, &sys, &[edit]).unwrap();
            assert_eq!(fake.readings[id].value, Some(0));
            let restore = Edit::plan(&sys, id, fake.readings[id], Choice::Restore).unwrap();
            stage(&mut fake, Access::Account, &sys, &sys, &[restore]).unwrap();
            assert_eq!(fake.readings[id], edit.before);
        }
    }
}
