use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::mem;
use std::process::ExitCode;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{NIN_SELECT, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    KillTimer, MSG, PBT_APMRESUMEAUTOMATIC, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SW_SHOWNORMAL, SetTimer, TranslateMessage, WM_APP, WM_CONTEXTMENU,
    WM_DESTROY, WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_OVERLAPPED,
};

use crate::autostart;
use crate::engine::Mode;
use crate::i18n::{self, Translations};
use crate::menu::{
    self, ID_AUTOSTART, ID_CHECK_UPDATES, ID_DOWNLOAD_UPDATE, ID_EXCEPTION_FIRST, ID_HIDE_ALL,
    ID_LANGUAGE_AUTOMATIC, ID_LANGUAGE_FIRST, ID_MODE_ALL_ICONS, ID_MODE_NEW_ICONS, ID_MODE_OFF,
    ID_NOTIFICATIONS, ID_QUIT, ID_SHOW_ALL, ID_UNDO, MenuModel, MenuTexts, MenuToggles,
};
use crate::settings::Settings;
use crate::sync::{self, Previous};
use crate::theme;
use crate::tray::TrayIcon;
use crate::update::{self, Release};
use crate::wide::{from_wide, to_wide};

// Constants
const WINDOW_CLASS: &str = "TrayReveal.Window";
const WINDOW_TITLE: &str = "TrayReveal";
const WM_TRAY: u32 = WM_APP + 1;
const WM_REGISTRY_CHANGED: u32 = WM_APP + 2;
const WM_ALREADY_RUNNING: u32 = WM_APP + 3;
const WM_UPDATE_AVAILABLE: u32 = WM_APP + 4;
// Not exported by windows-sys; defined in shellapi.h as NIN_SELECT | NINF_KEY.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const TIMER_DEBOUNCE: usize = 1;
const TIMER_PERIODIC: usize = 2;
const DEBOUNCE_DELAY: Duration = Duration::from_millis(500);
// Explorer may write the icon settings more often than the debounce delay, for example while an
// app animates its icon; without an upper bound the synchronization would wait for the periodic timer.
const MAX_DEBOUNCE_WAIT: Duration = Duration::from_secs(3);
const PERIODIC_DELAY_MS: u32 = 15 * 60 * 1000;
const MAX_NAMES_IN_NOTIFICATION: usize = 5;

// State
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static PENDING_SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
}

struct State {
    tray: TrayIcon,
    settings: Settings,
    translations: Translations,
    unavailable: bool,
    undo: Option<Undo>,
    update: Option<Release>,
}

struct Undo {
    mode: Mode,
    exceptions: BTreeSet<String>,
    icons: Previous,
}

fn with_state<R>(action: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|state| state.try_borrow_mut().ok()?.as_mut().map(action))
}

// Running instance
pub fn signal_running_instance() {
    let class = to_wide(WINDOW_CLASS);
    let window = unsafe { FindWindowW(class.as_ptr(), ptr::null()) };
    if !window.is_null() {
        unsafe {
            PostMessageW(window, WM_ALREADY_RUNNING, 0, 0);
        }
    }
}

// Application
pub fn run() -> ExitCode {
    let Some(window) = create_window() else {
        return ExitCode::FAILURE;
    };
    let taskbar_created = to_wide("TaskbarCreated");
    TASKBAR_CREATED.store(
        unsafe { RegisterWindowMessageW(taskbar_created.as_ptr()) },
        Ordering::Relaxed,
    );

    let settings = Settings::load();
    let translations = Translations::load(settings.language.as_deref());
    let mut state = State {
        tray: TrayIcon::new(window),
        settings,
        translations,
        unavailable: false,
        undo: None,
        update: None,
    };
    theme::apply();
    crate::watcher::spawn(window, WM_REGISTRY_CHANGED);
    update::spawn(window, WM_UPDATE_AVAILABLE, || {
        Settings::load().check_updates
    });
    // Notifications modify the tray icon, so it has to exist before the first synchronization.
    state.tray.add(WM_TRAY);
    state.synchronize();
    STATE.with(|cell| *cell.borrow_mut() = Some(state));
    schedule_synchronization(window);
    unsafe {
        SetTimer(window, TIMER_PERIODIC, PERIODIC_DELAY_MS, None);
    }

    let mut message: MSG = unsafe { mem::zeroed() };
    while unsafe { GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
    STATE.with(|cell| cell.borrow_mut().take());
    ExitCode::SUCCESS
}

fn create_window() -> Option<HWND> {
    let instance = unsafe { GetModuleHandleW(ptr::null()) };
    let class = to_wide(WINDOW_CLASS);
    let title = to_wide(WINDOW_TITLE);
    let description = WNDCLASSEXW {
        cbSize: u32::try_from(mem::size_of::<WNDCLASSEXW>()).unwrap_or(0),
        lpfnWndProc: Some(window_procedure),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        ..unsafe { mem::zeroed() }
    };
    if unsafe { RegisterClassExW(&raw const description) } == 0 {
        return None;
    }
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        )
    };
    (!window.is_null()).then_some(window)
}

// Messages
unsafe extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TRAY => {
            let event = u32::try_from(lparam & 0xFFFF).unwrap_or(0);
            if matches!(event, WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT) {
                show_menu(window);
            }
            0
        }
        WM_REGISTRY_CHANGED => {
            schedule_synchronization(window);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_DEBOUNCE {
                unsafe {
                    KillTimer(window, TIMER_DEBOUNCE);
                }
            }
            PENDING_SINCE.with(|pending| pending.set(None));
            if with_state(State::synchronize).is_none() {
                schedule_synchronization(window);
            }
            0
        }
        WM_ALREADY_RUNNING => {
            with_state(|state| {
                let text = state.translations.text(i18n::NOTIFICATION_ALREADY_RUNNING);
                state.tray.notify(WINDOW_TITLE, &text);
            });
            0
        }
        WM_UPDATE_AVAILABLE => {
            with_state(State::announce_update);
            0
        }
        WM_SETTINGCHANGE => {
            if is_color_set_change(lparam) {
                theme::apply();
            }
            0
        }
        WM_POWERBROADCAST => {
            if wparam == PBT_APMRESUMEAUTOMATIC as usize {
                schedule_synchronization(window);
            }
            1
        }
        WM_DESTROY => {
            with_state(|state| state.tray.remove());
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ if message != 0 && message == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            with_state(|state| state.tray.add(WM_TRAY));
            schedule_synchronization(window);
            0
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn is_color_set_change(lparam: LPARAM) -> bool {
    if lparam == 0 {
        return false;
    }
    let text = lparam as *const u16;
    let length = (0..=theme::COLOR_SET_CHANGED.len())
        .take_while(|&index| unsafe { *text.add(index) } != 0)
        .count();
    let units = unsafe { std::slice::from_raw_parts(text, length) };
    from_wide(units) == theme::COLOR_SET_CHANGED
}

fn schedule_synchronization(window: HWND) {
    let now = Instant::now();
    let first = PENDING_SINCE.with(|pending| {
        let first = pending.get().unwrap_or(now);
        pending.set(Some(first));
        first
    });
    let delay = u32::try_from(debounce_delay(first, now).as_millis()).unwrap_or(u32::MAX);
    unsafe {
        SetTimer(window, TIMER_DEBOUNCE, delay, None);
    }
}

fn debounce_delay(first: Instant, now: Instant) -> Duration {
    MAX_DEBOUNCE_WAIT
        .saturating_sub(now.saturating_duration_since(first))
        .min(DEBOUNCE_DELAY)
}

// Behavior
impl State {
    fn synchronize(&mut self) -> Previous {
        let Ok(synchronized) = sync::synchronize(&mut self.settings) else {
            self.report(false);
            return Previous::new();
        };
        self.report(true);
        if self.settings.notifications && !synchronized.revealed.is_empty() {
            self.notify_revealed(&synchronized.revealed);
        }
        synchronized.previous
    }

    fn announce_update(&mut self) {
        // The check can still be running when it is switched off.
        if !self.settings.check_updates {
            return;
        }
        self.update = update::available();
        let Some(release) = &self.update else {
            return;
        };
        if self.settings.notified_version.as_ref() == Some(&release.version) {
            return;
        }
        let version = release.version.clone();
        let title = self.translations.text(i18n::NOTIFICATION_UPDATE_TITLE);
        let text = self
            .translations
            .format(i18n::NOTIFICATION_UPDATE_TEXT, &[("version", &version)]);
        self.tray.notify(&title, &text);
        self.settings.notified_version = Some(version);
        self.save();
    }

    fn remember(&mut self, mode: Mode, exceptions: BTreeSet<String>, icons: Previous) {
        if icons.is_empty() && mode == self.settings.mode && exceptions == self.settings.exceptions
        {
            return;
        }
        self.undo = Some(Undo {
            mode,
            exceptions,
            icons,
        });
    }

    fn undo(&mut self) {
        let Some(undo) = self.undo.take() else {
            return;
        };
        self.settings.mode = undo.mode;
        self.settings.exceptions = undo.exceptions;
        self.save();
        let succeeded = sync::restore(&undo.icons).is_ok();
        self.report(succeeded);
    }

    fn notify_revealed(&self, names: &[String]) {
        let title = self.translations.text(i18n::NOTIFICATION_REVEALED_TITLE);
        let text = if let [name] = names {
            self.translations
                .format(i18n::NOTIFICATION_REVEALED_ONE, &[("name", name)])
        } else {
            let mut listed = names
                .iter()
                .take(MAX_NAMES_IN_NOTIFICATION)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            if names.len() > MAX_NAMES_IN_NOTIFICATION {
                listed.push_str(", …");
            }
            self.translations.format(
                i18n::NOTIFICATION_REVEALED_MANY,
                &[("count", &names.len().to_string()), ("names", &listed)],
            )
        };
        self.tray.notify(&title, &text);
    }

    fn report(&mut self, succeeded: bool) {
        if succeeded {
            self.unavailable = false;
        } else if !self.unavailable {
            self.unavailable = true;
            let text = self.translations.text(i18n::NOTIFICATION_UNAVAILABLE);
            self.tray.notify(WINDOW_TITLE, &text);
        }
    }

    fn save(&mut self) {
        let succeeded = self.settings.save().is_ok();
        self.report(succeeded);
    }

    fn execute(&mut self, command: u32, model: &MenuModel) {
        let mode = self.settings.mode;
        let exceptions = self.settings.exceptions.clone();
        match command {
            ID_MODE_OFF | ID_MODE_NEW_ICONS | ID_MODE_ALL_ICONS => {
                self.settings.mode = match command {
                    ID_MODE_OFF => Mode::Off,
                    ID_MODE_ALL_ICONS => Mode::AllIcons,
                    _ => Mode::NewIcons,
                };
                self.save();
                let previous = self.synchronize();
                self.remember(mode, exceptions, previous);
            }
            ID_SHOW_ALL | ID_HIDE_ALL => {
                let result = sync::set_all(&self.settings, command == ID_SHOW_ALL);
                self.report(result.is_ok());
                if let Ok(previous) = result {
                    self.remember(mode, exceptions, previous);
                }
            }
            ID_UNDO => self.undo(),
            ID_CHECK_UPDATES => {
                self.settings.check_updates = !self.settings.check_updates;
                self.save();
                if self.settings.check_updates {
                    self.announce_update();
                } else {
                    self.update = None;
                }
            }
            ID_DOWNLOAD_UPDATE => {
                let url = self
                    .update
                    .as_ref()
                    .map_or(update::RELEASES_URL, |release| release.url.as_str());
                open_url(url);
            }
            ID_NOTIFICATIONS => {
                self.settings.notifications = !self.settings.notifications;
                self.save();
            }
            ID_AUTOSTART => {
                let succeeded = autostart::set_enabled(!model.toggles.autostart).is_ok();
                self.report(succeeded);
            }
            ID_LANGUAGE_AUTOMATIC => self.set_language(None),
            _ if command >= ID_EXCEPTION_FIRST => {
                if let Some(app) = model.app(command) {
                    let previous = self.toggle_exception(&app.key);
                    self.remember(mode, exceptions, previous);
                }
            }
            _ if command >= ID_LANGUAGE_FIRST => {
                if let Some(language) = model.language(command) {
                    self.set_language(Some(language.code.clone()));
                }
            }
            _ => {}
        }
    }

    fn set_language(&mut self, language: Option<String>) {
        self.settings.language = language;
        self.save();
        self.translations = Translations::load(self.settings.language.as_deref());
    }

    fn toggle_exception(&mut self, key: &str) -> Previous {
        let excepted = !self.settings.exceptions.remove(key);
        if excepted {
            self.settings.exceptions.insert(key.to_owned());
        }
        self.save();
        if !excepted && self.settings.mode == Mode::Off {
            return Previous::new();
        }
        let result = sync::set_app(key, !excepted);
        self.report(result.is_ok());
        result.unwrap_or_default()
    }

    fn menu_model(&self) -> MenuModel {
        let text = |key| self.translations.text(key);
        let apps = sync::installed_apps().unwrap_or_default();
        MenuModel {
            texts: MenuTexts {
                mode_off: text(i18n::MENU_MODE_OFF),
                mode_new_icons: text(i18n::MENU_MODE_NEW_ICONS),
                mode_all_icons: text(i18n::MENU_MODE_ALL_ICONS),
                show_all: text(i18n::MENU_SHOW_ALL),
                hide_all: text(i18n::MENU_HIDE_ALL),
                exceptions: text(i18n::MENU_EXCEPTIONS),
                exceptions_hint: text(i18n::MENU_EXCEPTIONS_HINT),
                exceptions_empty: text(i18n::MENU_EXCEPTIONS_EMPTY),
                notifications: text(i18n::MENU_NOTIFICATIONS),
                language: text(i18n::MENU_LANGUAGE),
                language_automatic: text(i18n::MENU_LANGUAGE_AUTOMATIC),
                autostart: text(i18n::MENU_AUTOSTART),
                quit: text(i18n::MENU_QUIT),
                undo: text(i18n::MENU_UNDO),
                check_updates: text(i18n::MENU_CHECK_UPDATES),
                download_update: self.update.as_ref().map_or_else(String::new, |release| {
                    self.translations.format(
                        i18n::MENU_UPDATE_AVAILABLE,
                        &[("version", &release.version)],
                    )
                }),
            },
            mode: self.settings.mode,
            toggles: MenuToggles {
                notifications: self.settings.notifications,
                autostart: autostart::is_enabled(),
                check_updates: self.settings.check_updates,
            },
            language: self.settings.language.clone(),
            languages: i18n::available_languages(),
            exceptions: apps
                .iter()
                .map(|app| self.settings.exceptions.contains(&app.key))
                .collect(),
            apps,
            right_to_left: self.translations.is_right_to_left(),
            can_undo: self.undo.is_some(),

            update: self.update.as_ref().map(|release| release.version.clone()),
        }
    }
}

// Menu
fn show_menu(window: HWND) {
    let Some(model) = with_state(|state| state.menu_model()) else {
        return;
    };
    match menu::show(window, &model) {
        Some(ID_QUIT) => unsafe {
            DestroyWindow(window);
        },
        Some(command) => {
            with_state(|state| state.execute(command, &model));
        }
        None => {}
    }
}

fn open_url(url: &str) {
    let operation = to_wide("open");
    let url = to_wide(url);
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            operation.as_ptr(),
            url.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

// Tests
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_quiet_but_not_longer_than_the_maximum() {
        let first = Instant::now();
        let after = |milliseconds| first + Duration::from_millis(milliseconds);
        assert_eq!(debounce_delay(first, first), DEBOUNCE_DELAY);
        assert_eq!(debounce_delay(first, after(2000)), DEBOUNCE_DELAY);
        assert_eq!(
            debounce_delay(first, after(2800)),
            Duration::from_millis(200)
        );
        assert_eq!(debounce_delay(first, after(3000)), Duration::ZERO);
        assert_eq!(debounce_delay(first, after(60_000)), Duration::ZERO);
    }
}
