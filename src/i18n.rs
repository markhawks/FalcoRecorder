//! Interface language: English by default, Italian available.
//!
//! The stored choice lives in `~/.config/falcorecorder/language` and is one
//! of `mixer` (default), `en` or `it`. With `mixer`, Recorder follows the
//! language FalcoMixer saved in `~/.config/falcomixer/language`, read only and
//! watched for changes. That file is Mixer's own preference, not a published
//! interface: when the IPC contract exists, the language should come from it.
use gtk4::{gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    It,
}

/// What the user picked in Settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Mixer,
    En,
    It,
}

impl Choice {
    pub const ALL: [Choice; 3] = [Choice::Mixer, Choice::En, Choice::It];
    fn key(self) -> &'static str {
        match self {
            Choice::Mixer => "mixer",
            Choice::En => "en",
            Choice::It => "it",
        }
    }
    /// Unknown or missing values mean "follow Mixer".
    pub fn parse(saved: Option<&str>) -> Self {
        match saved.map(str::trim) {
            Some("en") => Choice::En,
            Some("it") => Choice::It,
            _ => Choice::Mixer,
        }
    }
}

/// Mixer's rule: Italian only when its file says `it`, English otherwise.
pub fn mixer_lang(saved: Option<&str>) -> Lang {
    if saved.map(str::trim) == Some("it") {
        Lang::It
    } else {
        Lang::En
    }
}

pub fn resolve(choice: Choice, mixer: Option<&str>) -> Lang {
    match choice {
        Choice::En => Lang::En,
        Choice::It => Lang::It,
        Choice::Mixer => mixer_lang(mixer),
    }
}

type Hook = Box<dyn Fn() -> bool>;
thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::En) };
    static HOOKS: RefCell<Vec<Hook>> = const { RefCell::new(Vec::new()) };
}

pub fn lang() -> Lang {
    LANG.get()
}
/// English text first: it is the default and the reference wording.
pub fn tr<'a>(en: &'a str, it: &'a str) -> &'a str {
    match lang() {
        Lang::En => en,
        Lang::It => it,
    }
}
/// Decimal number with the separator of the current language.
pub fn num(value: f64, decimals: usize) -> String {
    let s = format!("{value:.decimals$}");
    match lang() {
        Lang::En => s,
        Lang::It => s.replace('.', ","),
    }
}

/// Run `apply` now and again after every language change, while `obj` lives.
pub fn bind<O: IsA<glib::Object>>(obj: &O, apply: impl Fn(&O) + 'static) {
    apply(obj);
    let weak = obj.downgrade();
    HOOKS.with_borrow_mut(|h| {
        h.push(Box::new(move || {
            weak.upgrade().map(|o| apply(&o)).is_some()
        }))
    });
}

pub fn set(l: Lang) {
    if LANG.replace(l) == l {
        return;
    }
    // Take the hooks out so a hook may bind new ones without a double borrow.
    let mut hooks = HOOKS.take();
    hooks.retain(|f| f());
    HOOKS.with_borrow_mut(|h| hooks.append(h));
    HOOKS.set(hooks);
}

pub struct Paths {
    pub own: PathBuf,
    pub mixer: PathBuf,
}

impl Paths {
    pub fn user() -> Self {
        let dir = glib::user_config_dir();
        Self {
            own: dir.join("falcorecorder/language"),
            mixer: dir.join("falcomixer/language"),
        }
    }
    pub fn choice(&self) -> Choice {
        Choice::parse(read(&self.own).as_deref())
    }
    pub fn mixer(&self) -> Option<String> {
        read(&self.mixer)
    }
    pub fn resolve(&self) -> Lang {
        resolve(self.choice(), self.mixer().as_deref())
    }
    /// Store the choice. Never writes Mixer's file.
    pub fn save(&self, c: Choice) -> std::io::Result<()> {
        if let Some(dir) = self.own.parent() {
            std::fs::create_dir_all(dir)?;
        }
        glib::file_set_contents(&self.own, c.key().as_bytes()).map_err(std::io::Error::other)
    }
}

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

/// Watch Mixer's language file; `changed` receives its new contents.
pub fn watch_mixer(
    paths: &Paths,
    changed: impl Fn(Option<String>) + 'static,
) -> Option<gio::FileMonitor> {
    let file = gio::File::for_path(&paths.mixer);
    let monitor = file
        .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        .ok()?;
    let path = paths.mixer.clone();
    monitor.connect_changed(move |_, _, _, event| {
        if matches!(
            event,
            gio::FileMonitorEvent::ChangesDoneHint
                | gio::FileMonitorEvent::Created
                | gio::FileMonitorEvent::Deleted
                | gio::FileMonitorEvent::Renamed
                | gio::FileMonitorEvent::MovedIn
        ) {
            changed(read(&path))
        }
    });
    Some(monitor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_is_the_default() {
        for saved in [None, Some(""), Some("fr"), Some("en\n")] {
            assert_eq!(mixer_lang(saved), Lang::En);
        }
        assert_eq!(mixer_lang(Some("it\n")), Lang::It);
        assert_eq!(Choice::parse(None), Choice::Mixer);
        assert_eq!(Choice::parse(Some("garbage")), Choice::Mixer);
        assert_eq!(resolve(Choice::Mixer, None), Lang::En);
    }
    #[test]
    fn own_choice_overrides_mixer() {
        assert_eq!(resolve(Choice::Mixer, Some("it")), Lang::It);
        assert_eq!(resolve(Choice::En, Some("it")), Lang::En);
        assert_eq!(resolve(Choice::It, None), Lang::It);
    }
    #[test]
    fn save_and_reload() {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/i18n-test"));
        let _ = std::fs::remove_dir_all(&dir);
        let p = Paths {
            own: dir.join("falcorecorder/language"),
            mixer: dir.join("falcomixer/language"),
        };
        assert_eq!(p.resolve(), Lang::En);
        std::fs::create_dir_all(dir.join("falcomixer")).unwrap();
        std::fs::write(&p.mixer, "it").unwrap();
        assert_eq!(p.resolve(), Lang::It);
        for c in Choice::ALL {
            p.save(c).unwrap();
            assert_eq!(p.choice(), c);
        }
        assert_eq!(
            std::fs::read_to_string(&p.mixer).unwrap(),
            "it",
            "Mixer's file is untouched"
        );
    }
    #[test]
    fn switching_runs_bound_hooks() {
        let obj = glib::Object::new::<glib::Object>();
        let seen = std::rc::Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        bind(&obj, move |_| {
            s.borrow_mut().push(tr("Cut", "Taglia").to_string())
        });
        set(Lang::It);
        assert_eq!(num(5.25, 2), "5,25");
        set(Lang::It);
        set(Lang::En);
        assert_eq!(*seen.borrow(), ["Cut", "Taglia", "Cut"]);
        drop(obj);
        set(Lang::It);
        assert_eq!(
            seen.borrow().len(),
            3,
            "hooks of dropped objects are removed"
        );
        set(Lang::En);
    }
}
