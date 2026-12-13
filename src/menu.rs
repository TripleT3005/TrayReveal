use std::mem;
use std::ptr;

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuRadioItem, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics,
    HMENU, MENUITEMINFOW, MF_BYCOMMAND, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    MIIM_BITMAP, PostMessageW, SM_CXSMICON, SetForegroundWindow, SetMenuItemInfoW, TPM_LAYOUTRTL,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_NULL,
};

use crate::engine::Mode;
use crate::i18n::Language;
use crate::icon_snapshot::{self, MenuBitmap};
use crate::sync::App as InstalledApp;
use crate::wide::to_wide;

// Commands
pub const ID_MODE_OFF: u32 = 1;
pub const ID_MODE_NEW_ICONS: u32 = 2;
pub const ID_MODE_ALL_ICONS: u32 = 3;
pub const ID_SHOW_ALL: u32 = 10;
pub const ID_HIDE_ALL: u32 = 11;
pub const ID_NOTIFICATIONS: u32 = 12;
pub const ID_AUTOSTART: u32 = 13;
pub const ID_QUIT: u32 = 14;
pub const ID_UNDO: u32 = 15;
pub const ID_CHECK_UPDATES: u32 = 16;
pub const ID_VERSION: u32 = 17;
pub const ID_LANGUAGE_AUTOMATIC: u32 = 100;
pub const ID_LANGUAGE_FIRST: u32 = 101;
pub const ID_EXCEPTION_FIRST: u32 = 1000;

// Model
pub struct MenuModel {
    pub texts: MenuTexts,
    pub mode: Mode,
    pub toggles: MenuToggles,
    pub language: Option<String>,
    pub languages: Vec<Language>,
    pub apps: Vec<InstalledApp>,
    pub exceptions: Vec<bool>,
    pub right_to_left: bool,
    pub can_undo: bool,
}

pub struct MenuToggles {
    pub notifications: bool,
    pub autostart: bool,
    pub check_updates: bool,
}

pub struct MenuTexts {
    pub mode_off: String,
    pub mode_new_icons: String,
    pub mode_all_icons: String,
    pub show_all: String,
    pub hide_all: String,
    pub exceptions: String,
    pub exceptions_hint: String,
    pub exceptions_empty: String,
    pub notifications: String,
    pub language: String,
    pub language_automatic: String,
    pub autostart: String,
    pub quit: String,
    pub undo: String,
    pub check_updates: String,
    pub version: String,
}

impl MenuModel {
    pub fn app(&self, command: u32) -> Option<&InstalledApp> {
        self.apps.get(index(command, ID_EXCEPTION_FIRST)?)
    }

    pub fn language(&self, command: u32) -> Option<&Language> {
        self.languages.get(index(command, ID_LANGUAGE_FIRST)?)
    }
}

struct Menu(HMENU);

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}

// Showing
pub fn show(window: HWND, model: &MenuModel) -> Option<u32> {
    let mut bitmaps = Vec::new();
    let menu = build_menu(model, &mut bitmaps)?;
    let direction = if model.right_to_left {
        TPM_LAYOUTRTL
    } else {
        0
    };
    let mut point = POINT { x: 0, y: 0 };
    let command = unsafe {
        GetCursorPos(&raw mut point);
        // Without the foreground window and the posted WM_NULL, a tray menu does not close
        // when the user clicks elsewhere (documented in the TrackPopupMenu remarks).
        SetForegroundWindow(window);
        let command = TrackPopupMenu(
            menu.0,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY | direction,
            point.x,
            point.y,
            0,
            window,
            ptr::null(),
        );
        PostMessageW(window, WM_NULL, 0, 0);
        command
    };
    drop(menu);
    u32::try_from(command).ok().filter(|&command| command != 0)
}

// Building
fn build_menu(model: &MenuModel, bitmaps: &mut Vec<MenuBitmap>) -> Option<Menu> {
    let menu = new_menu()?;
    let texts = &model.texts;
    append(&menu, MF_STRING, ID_MODE_OFF, &texts.mode_off);
    append(&menu, MF_STRING, ID_MODE_NEW_ICONS, &texts.mode_new_icons);
    append(&menu, MF_STRING, ID_MODE_ALL_ICONS, &texts.mode_all_icons);
    let mode = match model.mode {
        Mode::Off => ID_MODE_OFF,
        Mode::NewIcons => ID_MODE_NEW_ICONS,
        Mode::AllIcons => ID_MODE_ALL_ICONS,
    };
    unsafe {
        CheckMenuRadioItem(menu.0, ID_MODE_OFF, ID_MODE_ALL_ICONS, mode, MF_BYCOMMAND);
    }
    separator(&menu);
    append(&menu, MF_STRING, ID_SHOW_ALL, &texts.show_all);
    let hide_flags = if model.mode == Mode::AllIcons {
        MF_GRAYED
    } else {
        MF_STRING
    };
    append(&menu, hide_flags, ID_HIDE_ALL, &texts.hide_all);
    let undo_flags = if model.can_undo { MF_STRING } else { MF_GRAYED };
    append(&menu, undo_flags, ID_UNDO, &texts.undo);
    append_submenu(&menu, exceptions_menu(model, bitmaps)?, &texts.exceptions);
    separator(&menu);
    append(
        &menu,
        checked(model.toggles.notifications),
        ID_NOTIFICATIONS,
        &texts.notifications,
    );
    append_submenu(&menu, languages_menu(model)?, &texts.language);
    append(
        &menu,
        checked(model.toggles.autostart),
        ID_AUTOSTART,
        &texts.autostart,
    );
    append(
        &menu,
        checked(model.toggles.check_updates),
        ID_CHECK_UPDATES,
        &texts.check_updates,
    );
    separator(&menu);
    append(&menu, MF_STRING, ID_VERSION, &texts.version);
    append(&menu, MF_STRING, ID_QUIT, &texts.quit);
    Some(menu)
}

fn exceptions_menu(model: &MenuModel, bitmaps: &mut Vec<MenuBitmap>) -> Option<Menu> {
    let menu = new_menu()?;
    if model.apps.is_empty() {
        append(&menu, MF_GRAYED, 0, &model.texts.exceptions_empty);
        return Some(menu);
    }
    append(&menu, MF_GRAYED, 0, &model.texts.exceptions_hint);
    separator(&menu);
    let labels = app_labels(&model.apps);
    let icon_size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    for (index, (label, &excepted)) in labels.iter().zip(&model.exceptions).enumerate() {
        let id = ID_EXCEPTION_FIRST + u32::try_from(index).ok()?;
        append(&menu, checked(excepted), id, label);
        if let Some(bitmap) =
            icon_snapshot::menu_bitmap(&model.apps[index].snapshot, icon_size, excepted)
        {
            set_item_bitmap(&menu, id, &bitmap);
            bitmaps.push(bitmap);
        }
    }
    Some(menu)
}

fn languages_menu(model: &MenuModel) -> Option<Menu> {
    let menu = new_menu()?;
    append(
        &menu,
        MF_STRING,
        ID_LANGUAGE_AUTOMATIC,
        &model.texts.language_automatic,
    );
    separator(&menu);
    let mut selected = ID_LANGUAGE_AUTOMATIC;
    let mut last = ID_LANGUAGE_AUTOMATIC;
    for (index, language) in model.languages.iter().enumerate() {
        let id = ID_LANGUAGE_FIRST + u32::try_from(index).ok()?;
        append(&menu, MF_STRING, id, &language.name);
        if model
            .language
            .as_deref()
            .is_some_and(|code| code.eq_ignore_ascii_case(&language.code))
        {
            selected = id;
        }
        last = id;
    }
    unsafe {
        CheckMenuRadioItem(menu.0, ID_LANGUAGE_AUTOMATIC, last, selected, MF_BYCOMMAND);
    }
    Some(menu)
}

fn app_labels(apps: &[InstalledApp]) -> Vec<String> {
    let labels: Vec<String> = apps
        .iter()
        .map(|app| {
            let duplicate = apps
                .iter()
                .filter(|other| other.name.eq_ignore_ascii_case(&app.name))
                .count()
                > 1;
            if duplicate && !app.tooltip.is_empty() && !app.tooltip.eq_ignore_ascii_case(&app.name)
            {
                format!("{} – {}", app.name, app.tooltip)
            } else {
                app.name.clone()
            }
        })
        .collect();
    labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let same = |other: &&String| other.eq_ignore_ascii_case(label);
            if labels.iter().filter(same).count() > 1 {
                let number = labels[..index].iter().filter(same).count() + 1;
                format!("{label} ({number})")
            } else {
                label.clone()
            }
        })
        .collect()
}

// Items
fn new_menu() -> Option<Menu> {
    let menu = unsafe { CreatePopupMenu() };
    (!menu.is_null()).then_some(Menu(menu))
}

fn append(menu: &Menu, flags: u32, id: u32, text: &str) {
    let text = to_wide(&escape(text));
    unsafe {
        AppendMenuW(menu.0, flags, id as usize, text.as_ptr());
    }
}

fn append_submenu(menu: &Menu, submenu: Menu, text: &str) {
    let text = to_wide(&escape(text));
    let handle = submenu.0;
    // The parent menu owns and destroys the submenu from now on.
    mem::forget(submenu);
    unsafe {
        AppendMenuW(menu.0, MF_POPUP, handle as usize, text.as_ptr());
    }
}

fn set_item_bitmap(menu: &Menu, id: u32, bitmap: &MenuBitmap) {
    let info = MENUITEMINFOW {
        cbSize: u32::try_from(mem::size_of::<MENUITEMINFOW>()).unwrap_or(0),
        fMask: MIIM_BITMAP,
        hbmpItem: bitmap.handle(),
        ..unsafe { mem::zeroed() }
    };
    unsafe {
        SetMenuItemInfoW(menu.0, id, 0, &raw const info);
    }
}

fn separator(menu: &Menu) {
    unsafe {
        AppendMenuW(menu.0, MF_SEPARATOR, 0, ptr::null());
    }
}

fn checked(value: bool) -> u32 {
    if value {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&&")
}

fn index(command: u32, first: u32) -> Option<usize> {
    usize::try_from(command.checked_sub(first)?).ok()
}

// Tests
#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMenuItemCount, GetMenuItemID, GetMenuStringW, MF_BYPOSITION,
    };

    use super::*;

    const SEPARATOR: u32 = 0;

    fn model() -> MenuModel {
        let text = |value: &str| value.to_owned();
        MenuModel {
            texts: MenuTexts {
                mode_off: text("Off"),
                mode_new_icons: text("Show new icons"),
                mode_all_icons: text("Always show all icons"),
                show_all: text("Show all icons now"),
                hide_all: text("Hide all icons now"),
                exceptions: text("Exceptions"),
                exceptions_hint: text("Marked apps always stay hidden"),
                exceptions_empty: text("No tray icons found"),
                notifications: text("Notify about new icons"),
                language: text("Language"),
                language_automatic: text("Automatic"),
                autostart: text("Start with Windows"),
                quit: text("Quit"),
                undo: text("Undo last change"),
                check_updates: text("Check for updates"),
                version: text("Update available: 1.2.3"),
            },
            mode: Mode::NewIcons,
            toggles: MenuToggles {
                notifications: true,
                autostart: false,
                check_updates: true,
            },
            language: None,
            languages: Vec::new(),
            apps: Vec::new(),
            exceptions: Vec::new(),
            right_to_left: false,
            can_undo: false,
        }
    }

    fn items(menu: &Menu) -> Vec<(u32, String)> {
        let count = unsafe { GetMenuItemCount(menu.0) };
        (0..count)
            .map(|position| {
                let mut text = [0_u16; 64];
                let length = unsafe {
                    GetMenuStringW(
                        menu.0,
                        u32::try_from(position).unwrap(),
                        text.as_mut_ptr(),
                        64,
                        MF_BYPOSITION,
                    )
                };
                let length = usize::try_from(length).unwrap();
                let id = unsafe { GetMenuItemID(menu.0, position) };
                (id, String::from_utf16_lossy(&text[..length]))
            })
            .collect()
    }

    #[test]
    fn shows_the_version_between_the_update_check_and_quit() {
        let menu = build_menu(&model(), &mut Vec::new()).unwrap();
        let items = items(&menu);
        let bottom = &items[items.len() - 4..];
        assert_eq!(
            bottom.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            [ID_CHECK_UPDATES, SEPARATOR, ID_VERSION, ID_QUIT]
        );
        assert_eq!(bottom[2].1, "Update available: 1.2.3");
        assert_eq!(bottom[3].1, "Quit");
    }

    fn app(name: &str, tooltip: &str) -> InstalledApp {
        InstalledApp {
            key: format!("{name}|{tooltip}"),
            name: name.into(),
            tooltip: tooltip.into(),
            snapshot: Vec::new(),
        }
    }

    #[test]
    fn labels_apps_with_the_same_name_by_their_tooltip() {
        let apps = [
            app("Windows Explorer", "Volume"),
            app("Windows Explorer", "Network"),
            app("Steam", "Steam"),
        ];
        assert_eq!(
            app_labels(&apps),
            [
                "Windows Explorer – Volume",
                "Windows Explorer – Network",
                "Steam"
            ]
        );
    }

    #[test]
    fn numbers_apps_that_cannot_be_told_apart() {
        let apps = [
            app("Windows Explorer", ""),
            app("Windows Explorer", ""),
            app("Windows Explorer", "Volume"),
        ];
        assert_eq!(
            app_labels(&apps),
            [
                "Windows Explorer (1)",
                "Windows Explorer (2)",
                "Windows Explorer – Volume"
            ]
        );
    }

    #[test]
    fn escapes_menu_accelerators() {
        assert_eq!(escape("Tom & Jerry"), "Tom && Jerry");
    }
}
