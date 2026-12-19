//! Light or dark, as the system is set.
//!
//! On Windows, macOS and Android the web view knows. On Linux WebKitGTK only
//! looks whether the name of the GTK theme *ends* in `-dark`: Linux Mint's
//! `Mint-Y-Dark-Aqua` counts as light, and the setting desktops share
//! (`color-scheme` of the settings portal) is not asked at all. So the app
//! asks, tells the page before it draws anything, and again on a change.

use tauri::{Runtime, plugin::TauriPlugin};

/// The event with the new value; the page gets the first one as
/// `window.__NCM_DARK__`.
#[cfg(target_os = "linux")]
pub const EVENT: &str = "system-appearance";

/// The plugin that gives the page the system's appearance. Call it on the
/// main thread, before the app is built.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    let builder = tauri::plugin::Builder::new("appearance");
    #[cfg(target_os = "linux")]
    let builder = match linux::start() {
        Some(dark) => builder
            .js_init_script(format!("window.__NCM_DARK__ = {dark}; window.__NCM_LANGUAGES__ = {};", linux::languages()))
            .setup(|app, _| {
                linux::follow(app.clone());
                Ok(())
            }),
        None => builder,
    };
    builder.build()
}

/// What the settings portal and the theme say together. The portal's answer
/// counts (1 dark, 2 light); without one, a theme with the word "dark" in its
/// name is dark.
#[cfg(any(target_os = "linux", test))]
fn dark(portal: Option<u32>, theme: &str, prefers_dark: bool) -> bool {
    match portal {
        Some(1) => true,
        Some(2) => false,
        _ => {
            prefers_dark
                || theme.split(['-', '_', ' ', ':', '.']).any(|w| w.eq_ignore_ascii_case("dark") || w.eq_ignore_ascii_case("darker"))
        }
    }
}

/// `de_DE.UTF-8` as `de-DE`; "no language" (`C`) is left out.
#[cfg(any(target_os = "linux", test))]
fn language_tags<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let tag = name.split(['.', '@']).next().unwrap_or_default().replace('_', "-");
        if !tag.is_empty() && tag != "C" && tag != "POSIX" && !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

#[cfg(target_os = "linux")]
mod linux {
    use std::cell::Cell;

    use gtk::prelude::*;
    use gtk::{gio, glib};
    use tauri::{AppHandle, Emitter, Runtime};

    const BUS: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const SETTINGS: &str = "org.freedesktop.portal.Settings";
    const NAMESPACE: &str = "org.freedesktop.appearance";
    const KEY: &str = "color-scheme";

    thread_local! {
        /// Whether GTK itself was told to prefer dark before the app said so.
        static PREFERS_DARK: Cell<bool> = const { Cell::new(false) };
    }

    /// The number in the portal's answer, however often it is wrapped.
    fn number(v: &glib::Variant) -> Option<u32> {
        if v.type_() == glib::VariantTy::VARIANT {
            return number(&v.child_value(0));
        }
        if v.is_container() && v.n_children() == 1 {
            return number(&v.child_value(0));
        }
        v.get::<u32>()
    }

    /// The desktop's own setting; `None` without a portal or an answer. The
    /// start never waits longer than a second for it.
    fn portal(bus: &gio::DBusConnection) -> Option<u32> {
        let ask = |method: &str| {
            let key = (NAMESPACE, KEY).to_variant();
            let flags = gio::DBusCallFlags::NONE;
            bus.call_sync(Some(BUS), PATH, SETTINGS, method, Some(&key), None, flags, 1000, gio::Cancellable::NONE)
        };
        // `ReadOne` is newer than `Read`; only a portal that answers but
        // does not know it is asked again.
        let answer = match ask("ReadOne") {
            Err(e) if e.matches(gio::DBusError::UnknownMethod) => ask("Read"),
            other => other,
        };
        number(&answer.ok()?)
    }

    fn bus() -> Option<gio::DBusConnection> {
        gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()
    }

    fn decide(portal: Option<u32>, settings: &gtk::Settings) -> bool {
        // An AppImage starts with a theme of its own in the environment.
        let theme = settings.gtk_theme_name().map(|t| t.to_string()).unwrap_or_default();
        super::dark(portal, &theme, PREFERS_DARK.get())
    }

    /// Reads the appearance and tells GTK, for dialogs and the web view's
    /// own parts. `None` without a display.
    pub fn start() -> Option<bool> {
        gtk::init().ok()?;
        let settings = gtk::Settings::default()?;
        PREFERS_DARK.set(settings.is_gtk_application_prefer_dark_theme());
        let dark = decide(bus().as_ref().and_then(portal), &settings);
        settings.set_gtk_application_prefer_dark_theme(dark);
        Some(dark)
    }

    /// The languages of the desktop in order, as JSON. GLib reads them like
    /// every other program here; the web view looks at less.
    pub fn languages() -> String {
        serde_json::to_string(&super::language_tags(glib::language_names().iter().map(glib::GString::as_str)))
            .unwrap_or_else(|_| "[]".into())
    }

    /// Follows the portal and the theme while the app runs.
    pub fn follow<R: Runtime>(app: AppHandle<R>) {
        let Some(settings) = gtk::Settings::default() else { return };
        let bus = bus();
        let update = {
            let (settings, bus) = (settings.clone(), bus.clone());
            move |changed: Option<u32>| {
                let dark = decide(changed.or_else(|| bus.as_ref().and_then(portal)), &settings);
                settings.set_gtk_application_prefer_dark_theme(dark);
                let _ = app.emit(super::EVENT, dark);
            }
        };
        let on_theme = update.clone();
        settings.connect_gtk_theme_name_notify(move |_| on_theme(None));
        let Some(bus) = bus else { return };
        let subscription = bus.subscribe_to_signal(
            Some(BUS),
            Some(SETTINGS),
            Some("SettingChanged"),
            Some(PATH),
            Some(NAMESPACE),
            gio::DBusSignalFlags::NONE,
            move |signal| {
                let p = signal.parameters;
                if p.n_children() == 3 && p.child_value(1).str() == Some(KEY) {
                    update(number(&p.child_value(2)));
                }
            },
        );
        // It lasts as long as the app.
        std::mem::forget(subscription);
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn answers_are_unwrapped() {
            let value = 1u32.to_variant();
            let once = glib::Variant::from_variant(&value);
            let twice = glib::Variant::from_variant(&once);
            for v in [value.clone(), once.clone(), twice.clone(), glib::Variant::tuple_from_iter([twice])] {
                assert_eq!(number(&v), Some(1), "{v}");
            }
            assert_eq!(number(&"dark".to_variant()), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{dark, language_tags};

    #[test]
    fn languages_are_written_like_the_web_does() {
        let names = ["de_DE.UTF-8", "de_DE", "de.UTF-8", "de", "sr_RS@latin", "C"];
        assert_eq!(language_tags(names.into_iter()), ["de-DE", "de", "sr-RS"]);
        assert!(language_tags(["C.UTF-8", "C", "POSIX"].into_iter()).is_empty());
    }

    #[test]
    fn the_desktop_setting_counts_then_the_theme() {
        // Linux Mint: the portal says dark, the theme's name does not end so.
        assert!(dark(Some(1), "Mint-Y-Dark-Aqua", false));
        assert!(!dark(Some(2), "Mint-Y-Dark-Aqua", true));
        // No preference, or no portal.
        for portal in [None, Some(0), Some(7)] {
            for theme in ["Mint-Y-Dark-Aqua", "Mint-L-Darker-Blue", "Adwaita-dark", "Adwaita:dark", "Breeze-Dark"] {
                assert!(dark(portal, theme, false), "{theme}");
            }
            for theme in ["Mint-Y-Aqua", "Adwaita", "Darkness-Lite", ""] {
                assert!(!dark(portal, theme, false), "{theme}");
            }
            assert!(dark(portal, "Adwaita", true));
        }
    }
}
