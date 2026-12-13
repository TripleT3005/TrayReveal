use std::io;

use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

use crate::paths;
use crate::registry::RegistryKey;

// Constants
const RUN_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
// Task Manager and Settings > Apps > Startup switch a Run entry off here and keep the entry itself.
const STARTUP_APPROVED_PATH: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const VALUE_NAME: &str = "TrayReveal";
// The first byte of the approval is even (02) for an enabled and odd (03) for a disabled entry.
const DISABLED_FLAG: u8 = 1;

// Types
struct Autostart<'a> {
    root: HKEY,
    run_path: &'a str,
    approval_path: &'a str,
}

// Autostart
pub fn is_enabled() -> bool {
    command().is_some_and(|command| current_user().is_enabled(&command))
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let command = if enabled {
        Some(command().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?)
    } else {
        None
    };
    current_user().set(command.as_deref())
}

fn current_user() -> Autostart<'static> {
    Autostart {
        root: HKEY_CURRENT_USER,
        run_path: RUN_PATH,
        approval_path: STARTUP_APPROVED_PATH,
    }
}

fn command() -> Option<String> {
    paths::executable().map(|path| format!("\"{}\"", path.display()))
}

impl Autostart<'_> {
    fn is_enabled(&self, command: &str) -> bool {
        let registered = RegistryKey::open(self.root, self.run_path, KEY_READ)
            .ok()
            .and_then(|key| key.string(VALUE_NAME))
            .is_some_and(|value| value.eq_ignore_ascii_case(command));
        registered && !self.is_disabled_by_user()
    }

    fn is_disabled_by_user(&self) -> bool {
        RegistryKey::open(self.root, self.approval_path, KEY_READ)
            .ok()
            .and_then(|key| key.binary(VALUE_NAME))
            .is_some_and(|approval| is_disabled(&approval))
    }

    fn set(&self, command: Option<&str>) -> io::Result<()> {
        let run = RegistryKey::create(self.root, self.run_path, KEY_READ | KEY_WRITE)?;
        match command {
            Some(command) => run.set_string(VALUE_NAME, command)?,
            None => run.delete_value(VALUE_NAME)?,
        }
        // Without an approval, Windows starts the Run entry, so removing it also lifts a block
        // from Task Manager and leaves nothing behind when autostart is switched off.
        match RegistryKey::open(self.root, self.approval_path, KEY_WRITE) {
            Ok(approval) => approval.delete_value(VALUE_NAME),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

fn is_disabled(approval: &[u8]) -> bool {
    approval
        .first()
        .is_some_and(|flags| flags & DISABLED_FLAG != 0)
}

// Tests
#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Registry::KEY_ALL_ACCESS;

    use super::*;

    const COMMAND: &str = r#""C:\Program Files\TrayReveal\TrayReveal.exe""#;
    const ENABLED: [u8; 12] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    const DISABLED: [u8; 12] = [3, 0, 0, 0, 0x10, 0x2F, 0x6B, 0x4E, 0x86, 0xBC, 0x9C, 0x01];

    struct TestKey {
        path: String,
        key: RegistryKey,
    }

    impl TestKey {
        fn new(name: &str) -> Self {
            let path = format!(r"Software\TrayReveal-Test-{}-{name}", std::process::id());
            let key = RegistryKey::create(HKEY_CURRENT_USER, &path, KEY_ALL_ACCESS).unwrap();
            Self { path, key }
        }

        fn autostart(&self) -> Autostart<'static> {
            Autostart {
                root: self.key.handle(),
                run_path: "Run",
                approval_path: "StartupApproved",
            }
        }

        fn approve(&self, approval: &[u8]) {
            RegistryKey::create(self.key.handle(), "StartupApproved", KEY_ALL_ACCESS)
                .unwrap()
                .set_binary(VALUE_NAME, approval)
                .unwrap();
        }

        fn approval(&self) -> Option<Vec<u8>> {
            RegistryKey::open(self.key.handle(), "StartupApproved", KEY_READ)
                .ok()?
                .binary(VALUE_NAME)
        }

        fn run_value(&self) -> Option<String> {
            RegistryKey::open(self.key.handle(), "Run", KEY_READ)
                .ok()?
                .string(VALUE_NAME)
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = RegistryKey::delete_tree(HKEY_CURRENT_USER, &self.path);
        }
    }

    #[test]
    fn reads_the_approval_flags() {
        assert!(!is_disabled(&ENABLED));
        assert!(is_disabled(&DISABLED));
        assert!(!is_disabled(&[6]));
        assert!(is_disabled(&[7]));
        assert!(!is_disabled(&[]));
    }

    #[test]
    fn is_off_when_task_manager_disabled_it() {
        let test = TestKey::new("autostart-disabled");
        let autostart = test.autostart();
        assert!(!autostart.is_enabled(COMMAND));
        autostart.set(Some(COMMAND)).unwrap();
        assert!(autostart.is_enabled(COMMAND));
        test.approve(&ENABLED);
        assert!(autostart.is_enabled(COMMAND));
        test.approve(&DISABLED);
        assert!(!autostart.is_enabled(COMMAND));
        assert!(!autostart.is_enabled(r#""D:\Other\TrayReveal.exe""#));
    }

    #[test]
    fn switching_on_lifts_the_block_of_task_manager() {
        let test = TestKey::new("autostart-on");
        let autostart = test.autostart();
        autostart.set(Some(COMMAND)).unwrap();
        test.approve(&DISABLED);
        autostart.set(Some(COMMAND)).unwrap();
        assert!(autostart.is_enabled(COMMAND));
        assert_eq!(test.approval(), None);
        assert_eq!(test.run_value().as_deref(), Some(COMMAND));
    }

    #[test]
    fn switching_off_removes_the_entry_and_its_approval() {
        let test = TestKey::new("autostart-off");
        let autostart = test.autostart();
        autostart.set(Some(COMMAND)).unwrap();
        test.approve(&ENABLED);
        autostart.set(None).unwrap();
        assert!(!autostart.is_enabled(COMMAND));
        assert_eq!(test.run_value(), None);
        assert_eq!(test.approval(), None);
    }

    #[test]
    fn works_without_an_approval_key() {
        let test = TestKey::new("autostart-no-approval");
        let autostart = test.autostart();
        autostart.set(Some(COMMAND)).unwrap();
        assert!(autostart.is_enabled(COMMAND));
        autostart.set(None).unwrap();
        assert!(!autostart.is_enabled(COMMAND));
        assert!(
            RegistryKey::open(test.key.handle(), "StartupApproved", KEY_READ).is_err(),
            "switching autostart must not create the approval key"
        );
    }
}
