use std::collections::BTreeSet;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
use windows_sys::Win32::System::WindowsProgramming::DRIVE_REMOTE;

use crate::engine::{self, Change, Cleanup, Entry, Mode, Presence};
use crate::file_info::{display_name, file_name};
use crate::known_folders;
use crate::notify_icons::{self, DetailedIcon, NotifyIcon};
use crate::settings::Settings;
use crate::wide::to_wide;

// Constants
const STALE_GRACE_PERIOD: Duration = Duration::from_secs(3 * 24 * 60 * 60);

// Types
#[derive(Clone, Debug)]
pub struct App {
    pub key: String,
    pub name: String,
    pub tooltip: String,
    pub snapshot: Vec<u8>,
}

pub type Previous = Vec<(String, Option<bool>)>;

pub struct Synchronized {
    pub revealed: Vec<String>,
    pub previous: Previous,
}

// Synchronization
pub fn synchronize(settings: &mut Settings) -> io::Result<Synchronized> {
    let icons = notify_icons::read_all()?;
    let entries = entries(&icons);
    let plan = engine::plan(
        &entries,
        settings.known.as_ref(),
        settings.mode,
        &settings.exceptions,
    );
    let previous = previous_states(&icons, &plan.changes);
    notify_icons::apply(&plan.changes)?;
    let cleanup = if settings.mode == Mode::Off {
        Cleanup {
            missing_since: settings.missing_since.clone(),
            ..Cleanup::default()
        }
    } else {
        engine::cleanup(
            &presence(&icons),
            &settings.missing_since,
            now(),
            STALE_GRACE_PERIOD.as_secs(),
        )
    };
    notify_icons::delete(&cleanup.delete)?;
    let mut known = plan.known;
    known.retain(|id| !cleanup.delete.contains(id));
    if settings.known.as_ref() != Some(&known) || settings.missing_since != cleanup.missing_since {
        settings.known = Some(known);
        settings.missing_since = cleanup.missing_since;
        settings.save_state()?;
    }
    let revealed = plan
        .revealed
        .iter()
        .filter_map(|id| icons.iter().find(|icon| &icon.id == id))
        .map(|icon| app_name(&known_folders::resolve(&icon.executable_path)))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    Ok(Synchronized { revealed, previous })
}

pub fn set_all(settings: &Settings, promoted: bool) -> io::Result<Previous> {
    change(|entries| engine::set_all(entries, &settings.exceptions, promoted))
}

pub fn set_app(key: &str, promoted: bool) -> io::Result<Previous> {
    change(|entries| engine::set_key(entries, key, promoted))
}

pub fn restore(previous: &Previous) -> io::Result<()> {
    notify_icons::restore(previous)
}

fn change(plan: impl FnOnce(&[Entry]) -> Vec<Change>) -> io::Result<Previous> {
    let icons = notify_icons::read_all()?;
    let changes = plan(&entries(&icons));
    let previous = previous_states(&icons, &changes);
    notify_icons::apply(&changes)?;
    Ok(previous)
}

fn previous_states(icons: &[NotifyIcon], changes: &[Change]) -> Previous {
    changes
        .iter()
        .filter_map(|change| {
            let icon = icons.iter().find(|icon| icon.id == change.id)?;
            Some((icon.id.clone(), icon.promoted))
        })
        .collect()
}

fn entries(icons: &[NotifyIcon]) -> Vec<Entry> {
    icons.iter().map(NotifyIcon::entry).collect()
}

fn presence(icons: &[NotifyIcon]) -> Vec<Presence> {
    icons
        .iter()
        .map(|icon| Presence {
            id: icon.id.clone(),
            exists: file_presence(&known_folders::resolve(&icon.executable_path)),
        })
        .collect()
}

fn file_presence(path: &Path) -> Option<bool> {
    if !path.is_absolute() || is_network_path(path) {
        return None;
    }
    let root = path.ancestors().last()?;
    root.exists().then(|| path.is_file())
}

// A share that is offline blocks file access until the SMB timeout, and synchronization and the
// menu run on the UI thread, so network paths are never touched.
fn is_network_path(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    match prefix.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            let root = to_wide(&format!(r"{}:\", char::from(letter)));
            unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
        }
        Prefix::Verbatim(_) | Prefix::DeviceNS(_) => false,
    }
}

fn app_name(path: &Path) -> String {
    if is_network_path(path) {
        file_name(path)
    } else {
        display_name(path)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

// Apps
pub fn installed_apps() -> io::Result<Vec<App>> {
    let mut apps: Vec<App> = Vec::new();
    for DetailedIcon {
        icon,
        tooltip,
        snapshot,
    } in notify_icons::read_with_details()?
    {
        if apps.iter().any(|app| app.key == icon.key) {
            continue;
        }
        let path: PathBuf = known_folders::resolve(&icon.executable_path);
        if !is_network_path(&path) && !path.is_file() {
            continue;
        }
        apps.push(App {
            name: app_name(&path),
            key: icon.key,
            tooltip,
            snapshot,
        });
    }
    apps.sort_by_cached_key(|app| (app.name.to_lowercase(), app.tooltip.to_lowercase()));
    Ok(apps)
}

// Tests
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_whether_a_program_still_exists() {
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let windows = Path::new(&windows);
        assert_eq!(file_presence(&windows.join("explorer.exe")), Some(true));
        assert_eq!(
            file_presence(&windows.join("TrayRevealMissing.exe")),
            Some(false)
        );
        assert_eq!(file_presence(Path::new(r"{0000}\app.exe")), None);
    }

    #[test]
    fn leaves_network_paths_untouched() {
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let share = Path::new(r"\\TrayRevealMissing.invalid\share\Tool.exe");
        assert!(is_network_path(share));
        assert!(is_network_path(Path::new(
            r"\\?\UNC\TrayRevealMissing.invalid\share\Tool.exe"
        )));
        assert!(!is_network_path(&Path::new(&windows).join("explorer.exe")));
        assert!(!is_network_path(Path::new(r"{0000}\app.exe")));
        assert_eq!(file_presence(share), None);
        assert_eq!(app_name(share), "Tool");
    }
}
