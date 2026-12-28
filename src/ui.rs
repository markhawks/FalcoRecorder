//! Main window, shared by demo and live mode.
use crate::{
    Args,
    demo::{Mode, RATE, SOURCES, Tape},
    draw::{self, clock},
    eq,
    i18n::{self, Choice, Lang, tr},
    live::{self, Live, Notice},
    pw::{Kind, Stop},
    tray,
};
use gtk4::{self as gtk, Orientation::*, gdk, glib, prelude::*};
use std::{cell::Cell, cell::RefCell, rc::Rc, time::Duration};

const CSS: &str = "
.top .sim-badge {font:bold 11px sans-serif;letter-spacing:1px;color:#ffdc76;background:#241e12;border:1px solid #c39c50;border-radius:5px;padding:2px 8px;}
.top .caption {font-size:14px;color:#c9ced2;}
.top button.file {min-width:34px;min-height:32px;}
.top button.file:disabled {color:#6d7177;border-color:#44484e;}
.deck {padding:12px 14px 10px 14px;background:linear-gradient(#30353a,#1a1e22);}
.face {background:linear-gradient(#070e11,#102022);border:1px solid #536065;border-radius:7px;box-shadow:inset 0 2px 4px #000,0 1px #ffffff18;padding:6px 14px;}
.face .legend {font:bold 11px sans-serif;letter-spacing:1px;color:#aabdc1;}
.face .digits {font:bold 34px monospace;color:#55ffdf;text-shadow:0 0 6px #16e7dd66;}
.face .small {font:bold 14px monospace;color:#e0f3f5;}
.state {font:bold 14px monospace;letter-spacing:2px;}
.state.stop {color:#aabdc1;}
.state.play {color:#58ffbc;text-shadow:0 0 5px #58ffbc66;}
.state.pause {color:#ffd675;text-shadow:0 0 5px #ffbd4266;}
.state.rec {color:#ff6a5f;text-shadow:0 0 6px #ff403688;}
.source-name {font-weight:800;font-size:19px;border-left:4px solid #16e7dd;padding-left:9px;color:#eee;}
.source-name.src-1 {border-color:#20baff;}
.source-name.src-2 {border-color:#bf83ff;}
.db {font:bold 20px monospace;color:#16e7dd;}
.db.src-1 {color:#20baff;}
.db.src-2 {color:#bf83ff;}
.screen {background:#080d0f;border:2px solid #08090a;border-top-color:#020303;border-radius:6px;box-shadow:0 1px #ffffff1c;}
.group-label {font:bold 10px sans-serif;letter-spacing:2px;color:#8d969b;}
.key {min-height:50px;padding:2px 6px;}
.key .cap {font:bold 11px sans-serif;letter-spacing:1px;}
.key:disabled {color:#73777c;}
.key.rec {color:#ff7b70;}
.key.rec image {color:#ff4a3d;}
.key.rec:disabled image {color:#7c4a46;}
.key.rec.blink image, .state.blink {opacity:0.25;}
.key.wind.on {background:linear-gradient(#112430,#183c52);color:#a9e2ff;box-shadow:inset 0 0 5px #20baff,0 2px 3px black;}
.face.deck-face {padding:3px;}
.face .levels scale {min-height:16px;padding:0;margin:0;}
.face .levels scale trough {min-height:4px;background:#1d2c2f;border:none;outline:none;box-shadow:none;border-radius:2px;}
.face .levels scale highlight {background:#16e7dd;border-radius:2px;}
.face .levels scale slider {min-width:12px;min-height:12px;margin:-5px;background:#d8e4e2;border-radius:6px;box-shadow:none;border:none;}
.face .levels scale:disabled highlight {background:#3a4a4c;}
.face .levels .level-value {font-family:monospace;font-size:12px;color:#9fe9df;}
.face.tone {padding:6px 8px 6px 10px;}
.face.tone .tone-group {border:1px solid #2b3a3e;border-radius:8px;padding:6px 10px 4px;background:rgba(0,0,0,0.18);}
.face.tone .tone-rec {border-left:3px solid #c0392b;}
.face.tone .tone-play {border-left:3px solid #1f8f86;}
.face.tone .tone-hz {font-size:9px;color:#6f8589;}
.face.tone .tone-title {font-weight:800;font-size:11px;letter-spacing:1px;color:#aabdc1;}
.face.tone button.tone-on {min-height:20px;padding:0 8px;font-size:10px;font-weight:800;}
.face.tone button.tone-on:checked {background:#1f8f86;color:#fff;}
.face.tone .legend {font-size:10px;}
.face.tone .level-value {font-family:monospace;font-size:11px;color:#9fe9df;}
headerbar button.eq-key, .eq-key {font-weight:800;}
.face .levels button.mute {min-height:22px;min-width:26px;padding:0 4px;}
.face .levels button.mute:checked {background:#c0392b;color:#fff;}
.screen scrollbar.take-scroll {background:#0b1416;border-top:1px solid #1d2c2f;}
.screen scrollbar.take-scroll slider {min-height:8px;min-width:40px;background:#16e7dd;opacity:0.55;border-radius:4px;}
.screen scrollbar.take-scroll slider:hover {opacity:0.85;}
.screen scrollbar.take-scroll:disabled slider {opacity:0.15;}
.face .file-name {color:#9fe9df;font-weight:normal;}
.face dropdown.source-pick {border-left:4px solid #16e7dd;padding-left:6px;}
.face dropdown.source-pick.src-1 {border-color:#20baff;}
.face dropdown.source-pick.src-2 {border-color:#bf83ff;}
.face dropdown.source-pick > button {font-weight:700;font-size:15px;}
.top menubutton.about > button {border:none;background:none;box-shadow:none;padding:0 4px;min-height:0;}
.top menubutton.about > button:hover {background:#ffffff12;}
.face button.meter-toggle {font:bold 10px sans-serif;letter-spacing:1px;min-height:20px;padding:0 7px;}
.key.on {background:linear-gradient(#312513,#503b16);color:#ffdc76;box-shadow:inset 0 0 5px #ffcf52,0 2px 3px black;}
.key.rec.on {background:linear-gradient(#3a1313,#6b1c1c);color:#ffd0ca;box-shadow:inset 0 0 6px #ff5040,0 2px 3px black;}
.key.play.on {background:linear-gradient(#0f2a20,#174a36);color:#a8ffd9;box-shadow:inset 0 0 5px #58ffbc,0 2px 3px black;}
.statusline {font-size:12px;color:#aab3b8;background:#111316;border-top:1px solid #08090a;padding:5px 15px;}
.statusline .warn {color:#ffdc76;}
.settings .note {font-size:12px;color:#aab3b8;}
.settings .warn {font-size:12px;color:#ffdc76;}
/* Mixer outlines every :focus-visible widget; only controls should show it. */
box:focus-visible {outline:none;}
";

/// English and Italian wording of one text.
type Text = (&'static str, &'static str);

fn area(
    height: i32,
    name: Text,
    draw: impl Fn(&gtk::cairo::Context, f64, f64) + 'static,
) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::builder()
        .accessible_role(gtk::AccessibleRole::Img)
        .content_height(height)
        .build();
    i18n::bind(&a, move |a| {
        a.update_property(&[gtk::accessible::Property::Label(tr(name.0, name.1))])
    });
    a.set_draw_func(move |_, c, w, h| draw(c, w.into(), h.into()));
    a
}

fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    if !class.is_empty() {
        l.add_css_class(class);
    }
    l.set_xalign(0.);
    l
}

/// Label whose text follows the interface language.
fn text(t: Text, class: &str) -> gtk::Label {
    let l = label("", class);
    i18n::bind(&l, move |l| l.set_text(tr(t.0, t.1)));
    l
}

fn tip(w: &impl IsA<gtk::Widget>, t: Text) {
    i18n::bind(w.upcast_ref::<gtk::Widget>(), move |w| {
        w.set_tooltip_text(Some(tr(t.0, t.1)))
    });
}

/// A captioned row of hardware-style keys.
fn group(deck: &gtk::Box, caption: Text, keys: &[&gtk::Button]) {
    let g = gtk::Box::new(Vertical, 4);
    g.set_hexpand(true);
    let row = gtk::Box::new(Horizontal, 8);
    row.set_homogeneous(true);
    for k in keys {
        row.append(*k);
    }
    let l = text(caption, "group-label");
    l.set_xalign(0.5);
    g.append(&l);
    g.append(&row);
    deck.append(&g);
}

/// Transport-style key: a symbolic icon over a short caption.
fn key(icon: &str, face: Text, name: Text, hint: Text) -> gtk::Button {
    let k = gtk::Button::new();
    k.add_css_class("key");
    let inner = gtk::Box::new(Vertical, 2);
    inner.set_halign(gtk::Align::Center);
    inner.set_valign(gtk::Align::Center);
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(20);
    let cap = gtk::Label::new(None);
    cap.add_css_class("cap");
    inner.append(&image);
    inner.append(&cap);
    k.set_child(Some(&inner));
    i18n::bind(&k, move |k| {
        cap.set_text(tr(face.0, face.1));
        k.set_tooltip_text(Some(tr(hint.0, hint.1)));
        k.update_property(&[gtk::accessible::Property::Label(tr(name.0, name.1))]);
    });
    k
}

/// Description of what "Same as FalcoMixer" currently resolves to.
fn mixer_note(saved: Option<&str>) -> String {
    let lang = match i18n::mixer_lang(saved) {
        Lang::En => "English",
        Lang::It => "Italiano",
    };
    if saved.is_some() {
        format!(
            "{} {lang}",
            tr("FalcoMixer language:", "Lingua di FalcoMixer:")
        )
    } else {
        format!(
            "{} {lang}",
            tr(
                "FalcoMixer has not saved a language; its default is",
                "FalcoMixer non ha salvato una lingua; la predefinita è",
            )
        )
    }
}

/// Gear button with the language setting, placed like FalcoMixer's.
fn settings(override_lang: Option<Lang>) -> gtk::MenuButton {
    let paths = Rc::new(i18n::Paths::user());
    let gear = gtk::MenuButton::new();
    gear.set_icon_name("emblem-system-symbolic");
    gear.set_valign(gtk::Align::Center);
    i18n::bind(&gear, |w| {
        let l = tr("Settings", "Impostazioni");
        w.set_tooltip_text(Some(l));
        w.update_property(&[gtk::accessible::Property::Label(l)]);
    });
    let pop = gtk::Popover::new();
    // Reuse FalcoMixer's popover look.
    pop.add_css_class("rename");
    pop.add_css_class("master");
    pop.add_css_class("settings");
    let panel = gtk::Box::new(Vertical, 8);
    panel.append(&text(("Panels", "Pannelli"), "rename-title"));
    let tone = gtk::CheckButton::new();
    tone.set_action_name(Some("win.tone-panel"));
    i18n::bind(&tone, |w| {
        w.set_label(Some(tr(
            "Tone controls (bass, middle, treble)",
            "Controlli di tono (bassi, medi, alti)",
        )))
    });
    panel.append(&tone);
    panel.append(&text(("Language", "Lingua"), "rename-title"));
    let names: Vec<&str> = ["Auto · FalcoMixer", "English", "Italiano"].to_vec();
    let choices = gtk::DropDown::from_strings(&names);
    let choice = Rc::new(Cell::new(paths.choice()));
    choices.set_selected(
        Choice::ALL
            .iter()
            .position(|c| *c == choice.get())
            .unwrap_or(0) as u32,
    );
    i18n::bind(&choices, |w| {
        w.update_property(&[gtk::accessible::Property::Label(tr("Language", "Lingua"))])
    });
    panel.append(&choices);
    let note = label("", "note");
    note.set_wrap(true);
    note.set_max_width_chars(34);
    panel.append(&note);
    let warn = label("", "warn");
    warn.set_wrap(true);
    warn.set_max_width_chars(34);
    warn.set_visible(false);
    panel.append(&warn);
    if override_lang.is_some() {
        let l = text(
            (
                "Set with --lang for this session.",
                "Impostata con --lang per questa sessione.",
            ),
            "note",
        );
        l.set_wrap(true);
        l.set_max_width_chars(34);
        panel.append(&l);
    }
    // The note shows Mixer's state, and must follow both language and file.
    let refresh_note = {
        let (note, paths) = (note.clone(), paths.clone());
        move || note.set_text(&mixer_note(paths.mixer().as_deref()))
    };
    let r = refresh_note.clone();
    i18n::bind(&note, move |_| r());

    let (c, p, w) = (choice.clone(), paths.clone(), warn.clone());
    choices.connect_selected_notify(move |d| {
        let picked = Choice::ALL[(d.selected() as usize).min(2)];
        c.set(picked);
        i18n::set(i18n::resolve(picked, p.mixer().as_deref()));
        let failed = p.save(picked).is_err();
        w.set_text(tr(
            "Language not saved: it applies to this session only.",
            "Lingua non salvata: vale solo per questa sessione.",
        ));
        w.set_visible(failed);
    });
    // Follow Mixer while it is the chosen source. Reading only.
    let monitor = i18n::watch_mixer(&paths, move |saved| {
        if choice.get() == Choice::Mixer {
            i18n::set(i18n::mixer_lang(saved.as_deref()));
        }
        refresh_note();
    });
    // The monitor must live as long as the button: the handler owns it.
    gear.connect_destroy(move |_| {
        let _ = &monitor;
    });
    pop.set_child(Some(&panel));
    gear.set_popover(Some(&pop));
    gear
}

fn set_class(w: &impl IsA<gtk::Widget>, class: &str, on: bool) {
    if on {
        w.add_css_class(class)
    } else {
        w.remove_css_class(class)
    }
}

#[derive(Clone, Copy)]
enum Act {
    RecToggle,
    Rec,
    Play,
    Pause,
    Toggle,
    Stop,
    ZoomIn,
    ZoomOut,
    Cut,
    Undo,
    Home,
    End,
    Nudge(isize),
    Rew,
    Ffwd,
}

/// State shared by every widget callback.
struct Ctx {
    tape: RefCell<Tape>,
    /// Present in live mode only.
    live: Option<RefCell<Live>>,
}

impl Ctx {
    fn act(&self, a: Act) {
        let mut t = self.tape.borrow_mut();
        // STOP while winding only stops the tape where it is.
        if matches!(a, Act::Stop) && t.wind != 0 {
            t.wind = 0;
            return;
        }
        if let Some(live) = &self.live {
            let mut l = live.borrow_mut();
            match a {
                Act::Rec => l.start(&mut t),
                Act::RecToggle if l.capturing() => l.stop(&mut t),
                Act::RecToggle => l.start(&mut t),
                Act::Stop if l.capturing() => l.stop(&mut t),
                Act::Stop => l.halt(&mut t),
                Act::Play => l.play(&mut t),
                Act::Pause => l.pause(&mut t),
                Act::Toggle => l.toggle(&mut t),
                Act::Rew => l.wind(&mut t, -1),
                Act::Ffwd => l.wind(&mut t, 1),
                Act::Cut => l.cut(&mut t),
                Act::Undo => l.undo(&mut t),
                other => {
                    view(&mut t, other);
                    l.reseek(&t);
                }
            }
            return;
        }
        match a {
            Act::Rec => t.rec(),
            Act::RecToggle if t.mode == Mode::Rec => t.stop(),
            Act::RecToggle => t.rec(),
            Act::Play => t.play(),
            Act::Pause => t.pause(),
            Act::Toggle => t.toggle(),
            Act::Stop => t.stop(),
            Act::Cut => t.cut(),
            Act::Undo => t.restore(),
            Act::Rew => t.wind(-1),
            Act::Ffwd => t.wind(1),
            other => view(&mut t, other),
        }
    }
}

/// Context menu of the track, in the current language.
fn track_menu(recording: bool) -> gtk::gio::Menu {
    // English, Italian, action, shortcut shown on the right.
    type Item = (&'static str, &'static str, &'static str, &'static str);
    let section = |items: &[Item]| {
        let m = gtk::gio::Menu::new();
        for (en, it, action, accel) in items {
            let i = gtk::gio::MenuItem::new(Some(tr(en, it)), Some(&format!("tape.{action}")));
            if !accel.is_empty() {
                i.set_attribute_value("accel", Some(&accel.to_variant()));
            }
            m.append_item(&i);
        }
        m
    };
    let menu = gtk::gio::Menu::new();
    let rec: Item = if recording {
        ("Stop recording", "Ferma registrazione", "rec", "r")
    } else {
        ("Record", "Registra", "rec", "r")
    };
    menu.append_section(
        None,
        &section(&[
            rec,
            ("Play", "Riproduci", "play", "space"),
            ("Pause", "Pausa", "pause", "space"),
            ("Stop", "Stop", "stop", "Escape"),
            ("Rewind", "Riavvolgi", "rew", "<Shift>Left"),
            ("Fast forward", "Avanti veloce", "ffwd", "<Shift>Right"),
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            ("Go to start", "Vai all'inizio", "home", "Home"),
            ("Go to end", "Vai alla fine", "end", "End"),
            ("Zoom in", "Aumenta zoom", "zoom-in", "plus"),
            ("Zoom out", "Riduci zoom", "zoom-out", "minus"),
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            ("Cut selection", "Taglia selezione", "cut", "Delete"),
            ("Undo cut", "Annulla taglio", "undo", "<Control>z"),
            ("Reset…", "Reset…", "reset", ""),
        ]),
    );
    menu
}

/// NEW TRACK: an empty screen, ready for REC. The file of the current take
/// stays where it is; unsaved cuts are confirmed first.
fn new_track(c: &Rc<Ctx>, win: Option<&gtk::ApplicationWindow>) {
    let Some(live) = &c.live else {
        let mut t = c.tape.borrow_mut();
        if t.can_edit() {
            let source = t.source;
            *t = Tape::empty();
            t.synthetic = true;
            t.source = source;
        }
        return;
    };
    if !live.borrow().unsaved() {
        live.borrow_mut().reset(&mut c.tape.borrow_mut(), false);
        return;
    }
    confirm_discard(win, {
        let c = c.clone();
        move || {
            if let Some(l) = &c.live {
                l.borrow_mut().reset(&mut c.tape.borrow_mut(), false);
            }
        }
    });
}

/// Ask before losing cuts not saved with "Save as".
fn confirm_discard(win: Option<&gtk::ApplicationWindow>, discard: impl FnOnce() + 'static) {
    let dialog = gtk::AlertDialog::builder()
        .modal(true)
        .message(tr("Discard the cuts?", "Scartare i tagli?"))
        .detail(tr(
            "The recording has cuts not saved in any file. The recorded file stays whole; use Save as to keep the edited version.",
            "La registrazione ha tagli non salvati in alcun file. Il file registrato resta intero; usa Salva con nome per conservare la versione modificata.",
        ))
        .buttons([tr("Cancel", "Annulla"), tr("Discard cuts", "Scarta i tagli")])
        .cancel_button(0)
        .default_button(0)
        .build();
    dialog.choose(win, gtk::gio::Cancellable::NONE, move |r| {
        if r == Ok(1) {
            discard();
        }
    });
}

/// RESET: the demo clears at once; a real take asks what to do with its file.
fn ask_reset(c: &Rc<Ctx>, win: Option<&gtk::ApplicationWindow>) {
    let Some(live) = &c.live else {
        let mut t = c.tape.borrow_mut();
        if t.can_edit() {
            let source = t.source;
            *t = Tape::empty();
            t.synthetic = true;
            t.source = source;
        }
        return;
    };
    let Some(take) = live.borrow().take.clone() else {
        // Nothing saved (yet) to decide about: just clear the screen.
        live.borrow_mut().reset(&mut c.tape.borrow_mut(), false);
        return;
    };
    let unsaved = if take.edited() {
        tr(
            "\nCuts not saved with Save as are lost.",
            "\nI tagli non salvati con Salva con nome vanno persi.",
        )
    } else {
        ""
    };
    let dialog = gtk::AlertDialog::builder()
        .modal(true)
        .message(tr("Reset the recording?", "Azzerare la registrazione?"))
        .detail(format!(
            "{}\n{}{unsaved}",
            file_name(&take.source),
            tr(
                "Clear removes it from the screen and keeps the file. Move to Trash also moves the file to the Trash, where it can still be restored.",
                "Togli la toglie dallo schermo e conserva il file. Sposta nel Cestino sposta anche il file nel Cestino, da cui si può ancora ripristinare.",
            )
        ))
        .buttons([
            tr("Cancel", "Annulla"),
            tr("Clear", "Togli"),
            tr("Move to Trash", "Sposta nel Cestino"),
        ])
        .cancel_button(0)
        .default_button(1)
        .build();
    let c = c.clone();
    dialog.choose(win, gtk::gio::Cancellable::NONE, move |r| {
        if let (Ok(choice @ 1..=2), Some(l)) = (r, &c.live) {
            l.borrow_mut().reset(&mut c.tape.borrow_mut(), choice == 2);
        }
    });
}

fn view(t: &mut Tape, a: Act) {
    match a {
        Act::ZoomIn => t.zoom_in(),
        Act::ZoomOut => t.zoom_out(),
        Act::Home | Act::Stop => t.seek(0),
        Act::End => {
            let n = t.len();
            t.seek(n)
        }
        Act::Nudge(s) => t.nudge(s),
        _ => {}
    }
}

pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Input => tr("Input", "Ingresso"),
        Kind::Monitor => tr("What you hear", "Ciò che senti"),
        Kind::App => tr("App", "App"),
    }
}

fn stop_text(s: &Stop) -> String {
    match s {
        Stop::Disconnected => tr(
            "the source was disconnected",
            "la sorgente è stata scollegata",
        )
        .into(),
        Stop::Overflow => tr(
            "the disk could not keep up",
            "il disco non riusciva a tenere il passo",
        )
        .into(),
        Stop::WriterGone => tr(
            "the file could not be written",
            "impossibile scrivere il file",
        )
        .into(),
        Stop::Error(e) => format!("PipeWire: {e}"),
    }
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into())
}

/// Status line text for live mode, and whether it is a warning.
fn live_status(l: &Live) -> (String, bool) {
    if let Some(e) = &l.fatal {
        return (
            format!(
                "{} {e}",
                tr("PipeWire is not available:", "PipeWire non disponibile:")
            ),
            true,
        );
    }
    match &l.notice {
        Some(Notice::Saved {
            path,
            seconds,
            why,
            full,
        }) => {
            let mut s = format!(
                "{} {} ({} s)",
                tr("Saved", "Salvato"),
                file_name(path),
                i18n::num(*seconds, 1)
            );
            if *full {
                s += tr(
                    " · stopped at the WAV size limit (4 GB)",
                    " · fermato al limite di dimensione WAV (4 GB)",
                );
            }
            if let Some(w) = why {
                s += &format!(
                    " · {} {}",
                    tr("stopped because", "fermato perché"),
                    stop_text(w)
                );
            }
            (s, *full || why.is_some())
        }
        Some(Notice::Nothing(why)) => {
            let mut s = tr("Nothing was recorded", "Non è stato registrato nulla").to_string();
            if let Some(w) = why {
                s += &format!(": {}", stop_text(w));
            }
            (s, true)
        }
        Some(Notice::Failed(e)) => (
            format!(
                "{} {e}",
                tr("Recording failed:", "Registrazione non riuscita:")
            ),
            true,
        ),
        Some(Notice::Cleared(p)) => (
            format!(
                "{} {}",
                tr(
                    "Cleared from the screen; the file stays in its folder:",
                    "Tolta dallo schermo; il file resta nella sua cartella:"
                ),
                file_name(p)
            ),
            false,
        ),
        Some(Notice::Trashed(p)) => (
            format!(
                "{} {}",
                tr("Moved to the Trash:", "Spostato nel Cestino:"),
                file_name(p)
            ),
            false,
        ),
        Some(Notice::Error(e)) => (format!("{} {e}", tr("Error:", "Errore:")), true),
        Some(Notice::Moved(n, dir)) => (
            format!(
                "{} {n} · {}",
                tr(
                    "Recordings moved from \"Falco Recorder\" to",
                    "Registrazioni spostate da \"Falco Recorder\" a"
                ),
                dir.display()
            ),
            false,
        ),
        Some(Notice::Recovered(v)) => (
            format!(
                "{} {} · {}",
                tr(
                    "Recovered interrupted recordings:",
                    "Recuperate registrazioni interrotte:"
                ),
                v.len(),
                v.iter()
                    .map(|p| file_name(p))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            true,
        ),
        Some(Notice::NoSource) => (
            tr("No source to record from", "Nessuna sorgente da registrare").into(),
            true,
        ),
        Some(Notice::Opened(p)) => (
            if l.take.as_ref().is_some_and(|t| t.decoded) {
                format!(
                    "{} {} · {}",
                    tr("Opened", "Aperto"),
                    file_name(p),
                    tr(
                        "converted to WAV to play and edit; the file is unchanged, Save as writes WAV",
                        "convertito in WAV per ascolto e modifica; il file non cambia, Salva con nome scrive WAV"
                    )
                )
            } else {
                format!("{} {}", tr("Opened", "Aperto"), file_name(p))
            },
            false,
        ),
        Some(Notice::SavedAs(p)) => (
            if crate::live::is_mp3(p) {
                format!(
                    "{} {} · {}",
                    tr("Saved as MP3", "Salvato in MP3"),
                    p.display(),
                    tr(
                        "playback and edits continue on the WAV",
                        "ascolto e modifiche proseguono sul WAV"
                    )
                )
            } else {
                format!("{} {}", tr("Saved as", "Salvato come"), p.display())
            },
            false,
        ),
        Some(Notice::Loading(p)) => (
            format!("{} {}…", tr("Reading", "Lettura di"), file_name(p)),
            false,
        ),
        None if l.chosen_missing() && !l.sources.is_empty() => (
            tr(
                "The remembered source is not connected: using the default input",
                "La sorgente ricordata non è collegata: uso l'ingresso predefinito",
            )
            .into(),
            true,
        ),
        None if l.take.is_some() => {
            let t = l
                .take
                .as_ref()
                .map(|t| file_name(&t.source))
                .unwrap_or_default();
            if l.unsaved() {
                (
                    format!(
                        "{} {t} · {}",
                        tr("File:", "File:"),
                        tr(
                            "cut, not saved: Save as keeps the edit (the file stays whole)",
                            "tagliato, non salvato: Salva con nome conserva la modifica (il file resta intero)"
                        )
                    ),
                    true,
                )
            } else {
                (format!("{} {t}", tr("File:", "File:")), false)
            }
        }
        None => {
            let home = glib::home_dir();
            let dir = match l.dir.strip_prefix(&home) {
                Ok(rest) => format!("~/{}", rest.display()),
                Err(_) => l.dir.display().to_string(),
            };
            (
                format!("{} {dir}", tr("Recordings in", "Registrazioni in")),
                false,
            )
        }
    }
}

/// Drop-down at least `min` characters wide, growing up to `max` when the
/// window has room; the open list shows whole names. With `bare`, the
/// closed button leaves out a "Kind · " prefix to make room for the name.
fn dropdown(model: &gtk::StringList, min: i32, max: i32, bare: bool) -> gtk::DropDown {
    let factory = move |max: i32, bare: bool| {
        let f = gtk::SignalListItemFactory::new();
        f.connect_setup(move |_, item| {
            let l = gtk::Label::new(None);
            l.set_xalign(0.);
            l.set_hexpand(true);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            l.set_max_width_chars(max);
            // Ellipsized labels otherwise shrink to a few characters.
            l.set_width_chars(max.min(min));
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                item.set_child(Some(&l));
            }
        });
        f.connect_bind(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            if let (Some(l), Some(s)) = (
                item.child().and_downcast::<gtk::Label>(),
                item.item().and_downcast::<gtk::StringObject>(),
            ) {
                let full = s.string();
                let shown = match full.split_once(" · ") {
                    Some((_, name)) if bare => name,
                    _ => full.as_str(),
                };
                l.set_text(shown);
                // The whole name, should it still be cut.
                l.set_tooltip_text(Some(&full));
            }
        });
        f
    };
    let d = gtk::DropDown::new(Some(model.clone()), gtk::Expression::NONE);
    d.set_factory(Some(&factory(max, bare)));
    d.set_list_factory(Some(&factory(100, false)));
    d.set_valign(gtk::Align::Center);
    d
}

/// A tone knob from −12 to +12 dB: drag up and down, the wheel or the
/// arrow keys; double click returns to 0.
type Setter = Rc<dyn Fn(f64)>;

fn knob(db: f64, name: Text, changed: impl Fn(f64) + 'static) -> (gtk::DrawingArea, Setter) {
    let value = Rc::new(Cell::new(db));
    let a = gtk::DrawingArea::builder()
        .accessible_role(gtk::AccessibleRole::Slider)
        .content_width(58)
        .content_height(52)
        .focusable(true)
        .build();
    let v = value.clone();
    a.set_draw_func(move |w, c, width, height| {
        draw::knob(
            c,
            width.into(),
            height.into(),
            v.get() / eq::RANGE,
            w.is_sensitive() && !w.has_css_class("bypassed"),
            w.has_focus(),
        )
    });
    let changed = Rc::new(changed);
    let set = {
        let (a, v, changed) = (a.clone(), value.clone(), changed.clone());
        Rc::new(move |db: f64| {
            let db = ((db * 2.).round() / 2.).clamp(-eq::RANGE, eq::RANGE);
            if db != v.get() {
                v.set(db);
                changed(db);
                a.update_property(&[
                    gtk::accessible::Property::ValueNow(db),
                    gtk::accessible::Property::ValueText(&format!("{db:+.1} dB")),
                ]);
                a.queue_draw();
            }
        })
    };
    a.update_property(&[
        gtk::accessible::Property::ValueMin(-eq::RANGE),
        gtk::accessible::Property::ValueMax(eq::RANGE),
        gtk::accessible::Property::ValueNow(db),
    ]);
    i18n::bind(&a, move |w| {
        w.update_property(&[gtk::accessible::Property::Label(tr(name.0, name.1))])
    });
    let drag = gtk::GestureDrag::new();
    let from = Rc::new(Cell::new(0.));
    let (f, v) = (from.clone(), value.clone());
    drag.connect_drag_begin(move |g, _, _| {
        f.set(v.get());
        if let Some(w) = g.widget() {
            w.grab_focus();
        }
    });
    let st = set.clone();
    drag.connect_drag_update(move |_, _, dy| st(from.get() - dy * 0.12));
    a.add_controller(drag);
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    let (st, v) = (set.clone(), value.clone());
    wheel.connect_scroll(move |_, _, dy| {
        st(v.get() - dy * 0.5);
        glib::Propagation::Stop
    });
    a.add_controller(wheel);
    let click = gtk::GestureClick::new();
    let st = set.clone();
    click.connect_pressed(move |_, n, _, _| {
        if n == 2 {
            st(0.)
        }
    });
    a.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    let (st, v) = (set.clone(), value.clone());
    keys.connect_key_pressed(move |_, k, _, _| {
        let step = match k {
            gdk::Key::Up | gdk::Key::Right => 0.5,
            gdk::Key::Down | gdk::Key::Left => -0.5,
            gdk::Key::Page_Up => 3.,
            gdk::Key::Page_Down => -3.,
            gdk::Key::Home | gdk::Key::_0 | gdk::Key::KP_0 => {
                st(0.);
                return glib::Propagation::Stop;
            }
            _ => return glib::Propagation::Proceed,
        };
        st(v.get() + step);
        glib::Propagation::Stop
    });
    a.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    let w = a.clone();
    focus.connect_enter(move |_| w.queue_draw());
    let w = a.clone();
    focus.connect_leave(move |_| w.queue_draw());
    a.add_controller(focus);
    (a, set)
}

/// One set of tone controls: `which` 0 for recording, 1 for playback.
fn tone_group(ctx: &Rc<Ctx>, which: usize) -> gtk::Box {
    let group = gtk::Box::new(Vertical, 4);
    group.add_css_class("tone-group");
    group.add_css_class(if which == 0 { "tone-rec" } else { "tone-play" });
    group.set_hexpand(true);
    let head = gtk::Box::new(Horizontal, 8);
    let title = text(
        if which == 0 {
            ("EQ REC · in the file", "EQ REC · nel file")
        } else {
            ("EQ PLAY · listening only", "EQ PLAY · solo ascolto")
        },
        "tone-title",
    );
    title.set_xalign(0.);
    title.set_hexpand(true);
    head.append(&title);
    let reset = gtk::Button::new();
    reset.add_css_class("tone-on");
    i18n::bind(&reset, |w| w.set_label(tr("FLAT", "PIATTO")));
    tip(
        &reset,
        (
            "All three bands back to 0 dB",
            "Le tre bande di nuovo a 0 dB",
        ),
    );
    head.append(&reset);
    let on = gtk::ToggleButton::new();
    on.add_css_class("tone-on");
    i18n::bind(&on, |w| w.set_label(tr("ON", "ON")));
    tip(
        &on,
        if which == 0 {
            (
                "Recording tone controls on or off. When on they are part of the recorded file and cannot be taken out afterwards; the meter shows the result.",
                "Controlli di tono di registrazione attivi o esclusi. Se attivi entrano nel file registrato e non si possono togliere dopo; il meter mostra il risultato.",
            )
        } else {
            (
                "Playback tone controls on or off. They change only what you hear, not the file or what Save As writes.",
                "Controlli di tono di riproduzione attivi o esclusi. Cambiano solo ciò che senti, non il file né ciò che scrive Salva con nome.",
            )
        },
    );
    head.append(&on);
    group.append(&head);
    let (db, bypass) = match &ctx.live {
        Some(l) => {
            let t = l.borrow().tones[which].clone();
            ([t.get(0), t.get(1), t.get(2)], t.bypassed())
        }
        None => ([0.; 3], false),
    };
    let row = gtk::Box::new(Horizontal, 0);
    row.set_homogeneous(true);
    let mut knobs = vec![];
    let mut setters: Vec<Setter> = vec![];
    for (band, (freq, names)) in eq::BANDS.iter().enumerate() {
        let col = gtk::Box::new(Vertical, 0);
        let name = text(*names, "legend");
        col.append(&name);
        let value = label("", "level-value");
        value.set_width_chars(6);
        let show = {
            let v = value.clone();
            move |db: f64| {
                v.set_text(&if db == 0. {
                    "0 dB".into()
                } else {
                    format!("{db:+.1}")
                })
            }
        };
        show(db[band]);
        let c = ctx.clone();
        let (k, set) = knob(db[band], *names, move |db| {
            show(db);
            if let Some(l) = &c.live {
                l.borrow_mut().set_tone(which, band, db);
            }
        });
        k.set_halign(gtk::Align::Center);
        let f = if *freq >= 1000. {
            format!("{} kHz", freq / 1000.)
        } else {
            format!("{freq} Hz")
        };
        let hz = label(&f, "tone-hz");
        for l in [&name, &value, &hz] {
            l.set_xalign(0.5);
        }
        col.append(&k);
        col.append(&value);
        col.append(&hz);
        row.append(&col);
        knobs.push(k);
        setters.push(set);
    }
    group.append(&row);
    reset.connect_clicked(move |_| setters.iter().for_each(|s| s(0.)));
    on.set_active(!bypass);
    let mark = {
        let knobs = knobs.clone();
        move |active: bool| {
            for k in &knobs {
                set_class(k, "bypassed", !active);
                k.queue_draw();
            }
        }
    };
    mark(!bypass);
    let c = ctx.clone();
    on.connect_toggled(move |b| {
        mark(b.is_active());
        if let Some(l) = &c.live {
            l.borrow_mut().set_tone_bypass(which, !b.is_active());
        }
    });
    if ctx.live.is_none() {
        group.set_sensitive(false);
    }
    group
}

pub fn build(app: &gtk::Application, args: &Args) {
    let css = gtk::CssProvider::new();
    // FalcoMixer's theme, copied in assets/falcomixer (see its README).
    css.load_from_data(include_str!("../assets/falcomixer/style.css"));
    let own = gtk::CssProvider::new();
    own.load_from_data(CSS);
    let display = gdk::Display::default().expect("no GTK display");
    for p in [&css, &own] {
        gtk::style_context_add_provider_for_display(
            &display,
            p,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    let demo = args.demo;
    let ctx = Rc::new(Ctx {
        tape: RefCell::new(if demo { Tape::new() } else { Tape::empty() }),
        live: (!demo).then(|| {
            // The folder was "Falco Recorder" before: move its recordings.
            let moved = if args.dir.is_none() {
                live::migrate_default()
            } else {
                Ok(0)
            };
            let dir = args.dir.clone().unwrap_or_else(live::default_dir);
            let mut l = Live::new(dir.clone());
            match moved {
                Ok(0) => {}
                Ok(n) if l.notice.is_none() => l.notice = Some(Notice::Moved(n, dir)),
                Ok(_) => {}
                Err(e) if l.notice.is_none() => {
                    l.notice = Some(Notice::Error(format!(
                        "{}: {e}",
                        tr(
                            "moving the recordings to the FalcoRecorder folder",
                            "spostamento delle registrazioni nella cartella FalcoRecorder"
                        )
                    )))
                }
                Err(_) => {}
            }
            RefCell::new(l)
        }),
    });
    if let (Some(f), Some(l)) = (&args.open, &ctx.live) {
        l.borrow_mut()
            .open_file(f.clone(), &mut ctx.tape.borrow_mut());
    }
    if demo && args.snapshot.is_some() {
        let mut t = ctx.tape.borrow_mut();
        t.select(8 * RATE, 13 * RATE);
        t.play();
        t.seek(10 * RATE + 10);
        t.pause();
    }

    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .title(if demo {
            "FalcoRecorder · Demo"
        } else {
            "FalcoRecorder · PipeWire"
        })
        .default_width(args.size.0)
        .default_height(args.size.1)
        .build();

    // Title bar, laid out like FalcoMixer's.
    let bar = gtk::Box::new(Horizontal, 12);
    bar.add_css_class("top");
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&bar));
    win.set_titlebar(Some(&handle));
    let logo = gtk::Image::new();
    if let Ok(t) = gdk::Texture::from_bytes(&glib::Bytes::from_static(include_bytes!(
        "../assets/falcomixer/falcon.svg"
    ))) {
        logo.set_paintable(Some(&t));
    }
    logo.set_pixel_size(40);
    logo.set_accessible_role(gtk::AccessibleRole::Presentation);
    // Logo and name open About, as in FalcoMixer.
    let wordmark = gtk::Box::new(Horizontal, 12);
    wordmark.append(&logo);
    wordmark.append(&label("FalcoRecorder", "caption"));
    let about_button = gtk::MenuButton::new();
    about_button.set_child(Some(&wordmark));
    about_button.set_has_frame(false);
    about_button.set_valign(gtk::Align::Center);
    about_button.add_css_class("about");
    tip(
        &about_button,
        ("About FalcoRecorder", "Informazioni su FalcoRecorder"),
    );
    i18n::bind(&about_button, |w| {
        w.update_property(&[gtk::accessible::Property::Label(tr(
            "About FalcoRecorder",
            "Informazioni su FalcoRecorder",
        ))])
    });
    let about = gtk::Popover::new();
    about.add_css_class("rename");
    about.add_css_class("master");
    let details = gtk::Box::new(Vertical, 6);
    details.set_margin_top(12);
    details.set_margin_bottom(12);
    details.set_margin_start(16);
    details.set_margin_end(16);
    let title = gtk::Label::new(Some("FalcoRecorder"));
    title.add_css_class("brand");
    let version = gtk::Label::new(None);
    i18n::bind(&version, |w| {
        w.set_text(&format!(
            "{} {} {}",
            tr("Version", "Versione"),
            env!("CARGO_PKG_VERSION"),
            crate::STAGE
        ))
    });
    let edition = gtk::Label::new(Some(if demo { "Demo" } else { "PipeWire · Live" }));
    let companion = gtk::Label::new(None);
    i18n::bind(&companion, |w| {
        w.set_text(tr("Companion to FalcoMixer", "Compagno di FalcoMixer"))
    });
    // The package build, as `rpm -q falcorecorder` shows it.
    let build = gtk::Label::new(None);
    build.add_css_class("dim-label");
    i18n::bind(&build, |w| {
        w.set_text(&match option_env!("FALCORECORDER_RPM") {
            Some(r) => format!("{} {r}", tr("Package", "Pacchetto")),
            None => tr("Development build", "Build di sviluppo").to_string(),
        })
    });
    details.append(&title);
    details.append(&version);
    details.append(&build);
    details.append(&edition);
    details.append(&companion);
    details.append(&gtk::Label::new(Some("AGPL-3.0-or-later")));
    about.set_child(Some(&details));
    about_button.set_popover(Some(&about));
    bar.append(&about_button);
    let c = ctx.clone();
    let led = area(14, ("Status", "Stato"), move |cr, w, h| {
        let fatal = c.live.as_ref().is_some_and(|l| l.borrow().fatal.is_some());
        draw::led(cr, w, h, if fatal { 0xff4036 } else { 0x47ff76 })
    });
    led.set_content_width(14);
    led.set_valign(gtk::Align::Center);
    bar.append(&led);
    let mode = gtk::Label::new(None);
    mode.set_markup(if demo {
        "<b>Demo</b>"
    } else {
        "<b>PipeWire</b>"
    });
    bar.append(&mode);
    if demo {
        let badge = text(("SIMULATED AUDIO", "AUDIO SIMULATO"), "sim-badge");
        badge.set_valign(gtk::Align::Center);
        tip(
            &badge,
            (
                "No real capture or playback: waveform and levels are generated by the program.",
                "Nessuna acquisizione né riproduzione reale: forma d'onda e livelli sono generati dal programma.",
            ),
        );
        bar.append(&badge);
    }
    let spacer = gtk::Box::new(Horizontal, 0);
    spacer.set_hexpand(true);
    bar.append(&spacer);
    // Source and channel lists live in the source face, where there is
    // room for whole device names.
    let names = gtk::StringList::new(&[]);
    if demo {
        for s in SOURCES {
            names.append(s.0);
        }
    }
    let src = dropdown(&names, 28, 90, true);
    src.set_hexpand(true);
    src.add_css_class("source-pick");
    if demo {
        tip(
            &src,
            (
                "Source for the next recording. Demo list: nothing is recorded.",
                "Sorgente della prossima registrazione. Elenco dimostrativo: non si registra nulla.",
            ),
        );
    } else {
        tip(
            &src,
            (
                "Source for the next recording: inputs, what you hear on an output, or one application",
                "Sorgente della prossima registrazione: ingressi, ciò che senti su un'uscita o una singola applicazione",
            ),
        );
    }
    i18n::bind(&src, |w| {
        w.update_property(&[gtk::accessible::Property::Label(tr(
            "Recording source",
            "Sorgente di registrazione",
        ))])
    });
    let channels = gtk::StringList::new(&[]);
    let chan = dropdown(&channels, 7, 12, false);
    chan.set_visible(!demo);
    tip(
        &chan,
        (
            "Record every channel of the source, or a single input as mono",
            "Registra tutti i canali della sorgente o un solo ingresso in mono",
        ),
    );
    i18n::bind(&chan, |w| {
        w.update_property(&[gtk::accessible::Property::Label(tr("Channels", "Canali"))])
    });
    let open = gtk::Button::from_icon_name("document-open-symbolic");
    open.add_css_class("file");
    open.set_valign(gtk::Align::Center);
    let save_as = gtk::Button::from_icon_name("document-save-as-symbolic");
    save_as.add_css_class("file");
    save_as.set_valign(gtk::Align::Center);
    if demo {
        open.set_sensitive(false);
        tip(
            &open,
            (
                "Open: not available in the demo",
                "Apri: non disponibile nella demo",
            ),
        );
    } else {
        tip(
            &open,
            (
                "Open an audio file to listen to it and edit it: WAV, MP3, FLAC, Ogg, M4A/AAC, ALAC, AIFF. The file itself is never changed.",
                "Apri un file audio per ascoltarlo e modificarlo: WAV, MP3, FLAC, Ogg, M4A/AAC, ALAC, AIFF. Il file non viene mai modificato.",
            ),
        );
        tip(
            &save_as,
            (
                "Save as: write the current recording (with its cuts) under a name and folder of your choice, as WAV or, with a name ending in .mp3, as MP3; the original stays",
                "Salva con nome: scrive la registrazione corrente (con i tagli) con nome e cartella a scelta, in WAV oppure, con un nome che finisce in .mp3, in MP3; l'originale resta",
            ),
        );
        // Save: the format follows the name's extension.
        let save_filters = || {
            let list = gtk::gio::ListStore::new::<gtk::FileFilter>();
            let f = gtk::FileFilter::new();
            f.set_name(Some(tr(
                "WAV (lossless) or MP3: type .wav or .mp3",
                "WAV (senza perdita) o MP3: scrivi .wav o .mp3",
            )));
            f.add_suffix("wav");
            f.add_suffix("mp3");
            list.append(&f);
            list
        };
        // Open: every readable audio file first, WAV only, everything.
        let audio_filters = || {
            let list = gtk::gio::ListStore::new::<gtk::FileFilter>();
            let audio = gtk::FileFilter::new();
            audio.set_name(Some(tr("Audio files", "File audio")));
            audio.add_suffix("wav");
            for e in crate::decode::EXTENSIONS {
                audio.add_suffix(e);
            }
            list.append(&audio);
            let wav = gtk::FileFilter::new();
            wav.set_name(Some("WAV"));
            wav.add_suffix("wav");
            list.append(&wav);
            let all = gtk::FileFilter::new();
            all.set_name(Some(tr("All files", "Tutti i file")));
            all.add_pattern("*");
            list.append(&all);
            list
        };
        let (c, w) = (ctx.clone(), win.downgrade());
        open.connect_clicked(move |_| {
            let Some(l) = &c.live else { return };
            let dialog = gtk::FileDialog::builder()
                .title(tr("Open audio file", "Apri file audio"))
                .modal(true)
                .filters(&audio_filters())
                .initial_folder(&gtk::gio::File::for_path(&l.borrow().dir))
                .build();
            let c = c.clone();
            dialog.open(
                w.upgrade().as_ref(),
                gtk::gio::Cancellable::NONE,
                move |r| {
                    if let (Ok(f), Some(l)) = (r, &c.live)
                        && let Some(p) = f.path()
                    {
                        l.borrow_mut().open_file(p, &mut c.tape.borrow_mut());
                    }
                },
            );
        });
        let (c, w) = (ctx.clone(), win.downgrade());
        save_as.connect_clicked(move |_| {
            let Some(l) = &c.live else { return };
            let Some(take) = l.borrow().take.clone() else {
                return;
            };
            let dialog = gtk::FileDialog::builder()
                .title(tr(
                    "Save recording as (WAV, or MP3 with a .mp3 name)",
                    "Salva registrazione con nome (WAV, o MP3 con nome .mp3)",
                ))
                .modal(true)
                .filters(&save_filters())
                // WAV unless the name ends in .mp3 (FLAC… are saved as WAV).
                .initial_name(format!(
                    "{}.wav",
                    take.source
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                ))
                .build();
            if let Some(dir) = take.source.parent() {
                dialog.set_initial_folder(Some(&gtk::gio::File::for_path(dir)));
            }
            let c = c.clone();
            dialog.save(
                w.upgrade().as_ref(),
                gtk::gio::Cancellable::NONE,
                move |r| {
                    if let (Ok(f), Some(l)) = (r, &c.live)
                        && let Some(mut p) = f.path()
                    {
                        if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("wav"))
                            && !crate::live::is_mp3(&p)
                        {
                            let mut name = p.file_name().unwrap_or_default().to_os_string();
                            name.push(".wav");
                            p.set_file_name(name);
                            // The dialog confirmed overwriting the name typed,
                            // not this one: never replace a file silently.
                            p = crate::wav::free_name(&p);
                        }
                        l.borrow_mut().save_as(p);
                    }
                },
            );
        });
    }
    let new = gtk::Button::from_icon_name("document-new-symbolic");
    new.add_css_class("file");
    new.set_valign(gtk::Align::Center);
    tip(
        &new,
        (
            "New track: clear the screen, ready to record. The current file stays in its folder  [Ctrl+N]",
            "Nuova traccia: schermo vuoto, pronto per registrare. Il file corrente resta nella sua cartella  [Ctrl+N]",
        ),
    );
    let (c, w) = (ctx.clone(), win.downgrade());
    new.connect_clicked(move |_| new_track(&c, w.upgrade().as_ref()));
    bar.append(&new);
    bar.append(&open);
    if !demo {
        bar.append(&save_as);
    }
    if demo {
        let save = gtk::Button::from_icon_name("document-save-symbolic");
        save.add_css_class("file");
        save.set_valign(gtk::Align::Center);
        save.set_sensitive(false);
        tip(
            &save,
            (
                "Save: the demo records nothing",
                "Salva: la demo non registra nulla",
            ),
        );
        bar.append(&save);
    } else {
        let folder = gtk::Button::from_icon_name("folder-music-symbolic");
        folder.add_css_class("file");
        folder.set_valign(gtk::Align::Center);
        tip(
            &folder,
            (
                "Open the recordings folder. Every recording is saved there automatically as WAV.",
                "Apri la cartella delle registrazioni. Ogni registrazione vi è salvata automaticamente in WAV.",
            ),
        );
        let (c, w) = (ctx.clone(), win.downgrade());
        folder.connect_clicked(move |_| {
            let Some(l) = &c.live else { return };
            let dir = l.borrow().dir.clone();
            let _ = std::fs::create_dir_all(&dir);
            gtk::FileLauncher::new(Some(&gtk::gio::File::for_path(&dir))).launch(
                w.upgrade().as_ref(),
                gtk::gio::Cancellable::NONE,
                |_| {},
            );
        });
        bar.append(&folder);
    }
    // Tone panel: shown or hidden from here, from Settings and from the
    // panel itself; remembered between runs.
    let tone_file = glib::user_config_dir().join("falcorecorder/panels");
    let tone_shown = std::fs::read_to_string(&tone_file)
        .map(|t| !t.lines().any(|l| l.trim() == "tone 0"))
        .unwrap_or(true);
    let tone_action =
        gtk::gio::SimpleAction::new_stateful("tone-panel", None, &tone_shown.to_variant());
    win.add_action(&tone_action);
    let eq_key = gtk::ToggleButton::with_label("EQ");
    eq_key.set_action_name(Some("win.tone-panel"));
    eq_key.set_valign(gtk::Align::Center);
    eq_key.add_css_class("eq-key");
    tip(
        &eq_key,
        (
            "Show or hide the tone controls (bass, middle, treble)",
            "Mostra o nascondi i controlli di tono (bassi, medi, alti)",
        ),
    );
    bar.append(&eq_key);
    bar.append(&settings(args.lang));
    bar.append(&gtk::WindowControls::new(gtk::PackType::End));

    let root = gtk::Box::new(Vertical, 0);
    root.set_size_request(720, 460);
    win.set_child(Some(&root));
    let deck = gtk::Box::new(Vertical, 10);
    deck.add_css_class("deck");
    deck.set_vexpand(true);
    root.append(&deck);

    // Counter and source/meter faces.
    let faces = gtk::Box::new(Horizontal, 12);
    // Set explicitly, so the cassette filling its face cannot make this
    // row take height from the waveform.
    faces.set_vexpand(false);
    deck.append(&faces);
    let counter = gtk::Box::new(Vertical, 0);
    counter.add_css_class("face");
    let head = gtk::Box::new(Horizontal, 8);
    let state = label("STOP", "state");
    // Fixed widths: changing texts must not resize the faces.
    state.set_width_chars(10);
    head.append(&state);
    let spacer = gtk::Box::new(Horizontal, 0);
    spacer.set_hexpand(true);
    head.append(&spacer);
    head.append(&text(("POSITION", "POSIZIONE"), "legend"));
    counter.append(&head);
    let position = label("", "digits");
    counter.append(&position);
    let totals = label("", "small");
    totals.set_width_chars(21);
    counter.append(&totals);
    // File being played or recorded; fixed width so the faces never move.
    let file = label("", "small");
    file.add_css_class("file-name");
    file.set_width_chars(21);
    file.set_max_width_chars(21);
    file.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    counter.append(&file);
    faces.append(&counter);

    // Cassette whose reels follow the transport.
    let reels = Rc::new(Cell::new((draw::Reels::default(), draw::ACCENT[0], false)));
    let deck_face = gtk::Box::new(Vertical, 0);
    deck_face.add_css_class("face");
    deck_face.add_css_class("deck-face");
    let r = reels.clone();
    let cassette = area(
        124,
        (
            "Cassette showing the transport",
            "Cassetta che mostra il trasporto",
        ),
        move |cr, w, h| {
            let (reels, colour, rec) = r.get();
            draw::cassette(cr, w, h, &reels, colour, rec)
        },
    );
    // Large and well in view: it fills its face, at the shape of a real
    // cassette (draw::cassette keeps 1.6 : 1).
    cassette.set_content_width(200);
    cassette.set_vexpand(true);
    cassette.set_hexpand(false);
    deck_face.append(&cassette);
    faces.append(&deck_face);

    let source = gtk::Box::new(Vertical, 4);
    source.add_css_class("face");
    source.set_hexpand(true);
    let line = gtk::Box::new(Horizontal, 10);
    let name = label("", "source-name");
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    // Grows with the window; the whole name is in the tooltip.
    name.set_max_width_chars(80);
    let desc = label("", "legend");
    desc.set_valign(gtk::Align::End);
    let db = label("", "db");
    db.set_width_chars(9);
    db.set_hexpand(true);
    db.set_xalign(1.);
    if demo {
        tip(&db, ("Simulated peak in dBFS", "Picco simulato in dBFS"));
    } else {
        tip(
            &db,
            (
                "Peak in dBFS: the source before REC, then the recording or the playback",
                "Picco in dBFS: la sorgente prima di REC, poi la registrazione o la riproduzione",
            ),
        );
    }
    // Row 1: source list (the whole name), channels; demo description.
    line.append(&src);
    line.append(&chan);
    if demo {
        line.append(&desc);
    }
    let meter_toggle = gtk::ToggleButton::new();
    meter_toggle.add_css_class("meter-toggle");
    meter_toggle.set_valign(gtk::Align::Center);
    i18n::bind(&meter_toggle, |b| b.set_label(tr("LEVEL", "LIVELLO")));
    tip(
        &meter_toggle,
        (
            "Show the level of the source before REC. The source stays open while this is on (the system may show the microphone in use); nothing is written to disk.",
            "Mostra il livello della sorgente prima di REC. La sorgente resta aperta finché è attivo (il sistema può indicare il microfono in uso); nulla viene scritto su disco.",
        ),
    );
    if let Some(l) = &ctx.live {
        meter_toggle.set_active(l.borrow().meter_on);
        let c = ctx.clone();
        meter_toggle.connect_toggled(move |b| {
            if let Some(l) = &c.live {
                l.borrow_mut().set_meter(b.is_active());
            }
        });
    }
    source.append(&line);
    let c = ctx.clone();
    let meter = area(
        32,
        if demo {
            ("Simulated level meter", "Indicatore di livello simulato")
        } else {
            ("Level meter", "Indicatore di livello")
        },
        move |cr, w, h| {
            let t = c.tape.borrow();
            draw::meter(cr, w, h, t.meter(), t.peak_hold())
        },
    );
    // Row 2: meter, then the dB number over the LEVEL switch.
    let row = gtk::Box::new(Horizontal, 10);
    meter.set_hexpand(true);
    row.append(&meter);
    let side = gtk::Box::new(Vertical, 2);
    side.set_valign(gtk::Align::Center);
    db.set_hexpand(false);
    side.append(&db);
    if !demo {
        meter_toggle.set_halign(gtk::Align::End);
        side.append(&meter_toggle);
    }
    row.append(&side);
    source.append(&row);
    // Row 3: recording level and playback volume. Both are the Recorder's
    // own; the device volume stays with the system or FalcoMixer.
    let levels = gtk::Box::new(Horizontal, 8);
    levels.add_css_class("levels");
    let (lo, hi) = (*live::IN_DB.start(), *live::IN_DB.end());
    let in_scale = gtk::Scale::with_range(Horizontal, lo, hi, 0.5);
    let out_scale = gtk::Scale::with_range(Horizontal, 0., 1., 0.01);
    let in_value = label("", "level-value");
    in_value.set_width_chars(7);
    in_value.set_xalign(1.);
    let out_value = label("", "level-value");
    out_value.set_width_chars(5);
    out_value.set_xalign(1.);
    for s in [&in_scale, &out_scale] {
        s.set_hexpand(true);
        s.set_draw_value(false);
        s.set_valign(gtk::Align::Center);
    }
    let show_in = {
        let v = in_value.clone();
        move |db: f64| {
            v.set_text(&format!(
                "{}{} dB",
                if db > 0. { "+" } else { "" },
                i18n::num(db, 1)
            ))
        }
    };
    let show_out = {
        let v = out_value.clone();
        move |x: f64| v.set_text(&format!("{}%", (x * 100.).round()))
    };
    if let Some(l) = &ctx.live {
        let l = l.borrow();
        in_scale.set_value(l.in_db);
        out_scale.set_value(l.out_vol);
    } else {
        in_scale.set_value(0.);
        out_scale.set_value(1.);
        in_scale.set_sensitive(false);
        out_scale.set_sensitive(false);
    }
    show_in(in_scale.value());
    show_out(out_scale.value());
    let c = ctx.clone();
    in_scale.connect_value_changed(move |s| {
        show_in(s.value());
        if let Some(l) = &c.live {
            l.borrow_mut().set_in_db(s.value());
        }
    });
    let c = ctx.clone();
    out_scale.connect_value_changed(move |s| {
        show_out(s.value());
        if let Some(l) = &c.live {
            l.borrow_mut().set_out_vol(s.value());
        }
    });
    // Double click: back to 0 dB / 100 %.
    for (s, home) in [(&in_scale, 0.), (&out_scale, 1.)] {
        let click = gtk::GestureClick::new();
        click.set_button(1);
        let w = s.clone();
        click.connect_pressed(move |_, n, _, _| {
            if n == 2 {
                w.set_value(home);
            }
        });
        s.add_controller(click);
    }
    if demo {
        tip(
            &in_scale,
            ("Demo: no audio to adjust", "Demo: nessun audio da regolare"),
        );
        tip(
            &out_scale,
            ("Demo: no audio to adjust", "Demo: nessun audio da regolare"),
        );
    } else {
        tip(
            &in_scale,
            (
                "Recording level: gain applied to what you record and to the meter (−30 to +20 dB, double click for 0 dB). The device volume is set in the system or in FalcoMixer.",
                "Livello di registrazione: guadagno applicato a ciò che registri e al meter (da −30 a +20 dB, doppio clic per 0 dB). Il volume del dispositivo si regola nel sistema o in FalcoMixer.",
            ),
        );
        tip(
            &out_scale,
            (
                "Playback volume of the Recorder only (double click for 100%). It does not change what is recorded or saved.",
                "Volume di riproduzione del solo Recorder (doppio clic per 100%). Non cambia ciò che viene registrato o salvato.",
            ),
        );
    }
    i18n::bind(&in_scale, |w| {
        w.update_property(&[gtk::accessible::Property::Label(tr(
            "Recording level",
            "Livello di registrazione",
        ))])
    });
    i18n::bind(&out_scale, |w| {
        w.update_property(&[gtk::accessible::Property::Label(tr(
            "Playback volume",
            "Volume di riproduzione",
        ))])
    });
    // Mutes, on the fly: recording and playback go on.
    // The icon shows the state: open, or muted (red).
    let mute = |icons: (&'static str, &'static str),
                tips: (&'static str, &'static str),
                name: (&'static str, &'static str)| {
        let b = gtk::ToggleButton::new();
        b.set_icon_name(icons.0);
        b.connect_toggled(move |b| b.set_icon_name(if b.is_active() { icons.1 } else { icons.0 }));
        b.add_css_class("mute");
        b.set_valign(gtk::Align::Center);
        tip(&b, tips);
        i18n::bind(&b, move |w| {
            w.update_property(&[gtk::accessible::Property::Label(tr(name.0, name.1))])
        });
        b
    };
    // An input is muted for the whole system, as GNOME does; monitors and
    // applications only in the Recorder.
    let mute_tip = |system: bool| -> Text {
        if system {
            (
                "Mute the input for the whole system, like GNOME: every application hears silence, the recording goes on",
                "Muta l'ingresso per tutto il sistema, come GNOME: tutte le applicazioni sentono silenzio, la registrazione continua",
            )
        } else {
            (
                "Mute the source in the Recorder: what is recorded becomes silence, the recording goes on",
                "Muta la sorgente nel Recorder: ciò che si registra diventa silenzio, la registrazione continua",
            )
        }
    };
    let in_mute = mute(
        (
            "audio-input-microphone-symbolic",
            "microphone-sensitivity-muted-symbolic",
        ),
        mute_tip(false),
        ("Mute source", "Muta sorgente"),
    );
    let mute_system = Rc::new(Cell::new(false));
    let shown = mute_system.clone();
    i18n::bind(&in_mute, move |w| {
        let t = mute_tip(shown.get());
        w.set_tooltip_text(Some(tr(t.0, t.1)))
    });
    let out_mute = mute(
        ("audio-volume-high-symbolic", "audio-volume-muted-symbolic"),
        (
            "Mute playback: nothing is heard, playback goes on",
            "Muta la riproduzione: non si sente nulla, la riproduzione continua",
        ),
        ("Mute playback", "Muta riproduzione"),
    );
    levels.append(&text(("IN", "IN"), "legend"));
    levels.append(&in_scale);
    levels.append(&in_value);
    levels.append(&in_mute);
    let gap = gtk::Box::new(Horizontal, 0);
    gap.set_width_request(6);
    levels.append(&gap);
    levels.append(&text(("OUT", "OUT"), "legend"));
    levels.append(&out_scale);
    levels.append(&out_value);
    levels.append(&out_mute);
    source.append(&levels);
    // Row 4: stereo output meter and balance.
    let out_row = gtk::Box::new(Horizontal, 8);
    out_row.add_css_class("levels");
    let c = ctx.clone();
    let out_meter = area(
        22,
        (
            "Output level, left and right",
            "Livello d'uscita, sinistro e destro",
        ),
        move |cr, w, h| {
            let lv = match &c.live {
                Some(l) => l.borrow_mut().out_meter(),
                None => {
                    let t = c.tape.borrow();
                    let v = if t.mode == Mode::Play { t.meter() } else { 0. };
                    [v, v]
                }
            };
            draw::stereo(cr, w, h, lv[0], lv[1])
        },
    );
    out_meter.set_hexpand(true);
    tip(
        &out_meter,
        (
            "What you hear: playback after volume, balance and mute, left and right. A mono file plays on both sides.",
            "Ciò che senti: la riproduzione dopo volume, bilanciamento e mute, sinistra e destra. Un file mono suona su entrambi i lati.",
        ),
    );
    let bal_scale = gtk::Scale::with_range(Horizontal, -1., 1., 0.02);
    bal_scale.set_draw_value(false);
    bal_scale.set_width_request(110);
    bal_scale.set_valign(gtk::Align::Center);
    bal_scale.add_css_class("balance");
    let bal_value = label("", "level-value");
    bal_value.set_width_chars(4);
    bal_value.set_xalign(1.);
    let show_bal = {
        let v = bal_value.clone();
        move |b: f64| {
            let n = (b.abs() * 100.).round();
            v.set_text(&if n == 0. {
                "C".to_string()
            } else {
                format!("{}{n}", if b < 0. { "L" } else { "R" })
            })
        }
    };
    tip(
        &bal_scale,
        (
            "Balance of playback between left and right (double click: centre). It does not change what is recorded or saved.",
            "Bilanciamento della riproduzione fra sinistra e destra (doppio clic: centro). Non cambia ciò che viene registrato o salvato.",
        ),
    );
    i18n::bind(&bal_scale, |w| {
        w.update_property(&[gtk::accessible::Property::Label(tr(
            "Balance",
            "Bilanciamento",
        ))])
    });
    if let Some(l) = &ctx.live {
        let l = l.borrow();
        bal_scale.set_value(l.balance);
    } else {
        bal_scale.set_value(0.);
        for w in [
            bal_scale.upcast_ref::<gtk::Widget>(),
            in_mute.upcast_ref(),
            out_mute.upcast_ref(),
        ] {
            w.set_sensitive(false);
        }
    }
    show_bal(bal_scale.value());
    let c = ctx.clone();
    bal_scale.connect_value_changed(move |s| {
        show_bal(s.value());
        if let Some(l) = &c.live {
            l.borrow_mut().set_balance(s.value());
        }
    });
    let click = gtk::GestureClick::new();
    let w = bal_scale.clone();
    click.connect_pressed(move |_, n, _, _| {
        if n == 2 {
            w.set_value(0.);
        }
    });
    bal_scale.add_controller(click);
    let c = ctx.clone();
    in_mute.connect_toggled(move |b| {
        // When the timer updates the button to follow the system mute it
        // already holds the state, and there is nothing to do.
        if let Some(Ok(mut l)) = c.live.as_ref().map(|l| l.try_borrow_mut()) {
            l.set_in_mute(b.is_active());
        }
    });
    let c = ctx.clone();
    out_mute.connect_toggled(move |b| {
        if let Some(l) = &c.live {
            l.borrow_mut().set_out_mute(b.is_active());
        }
    });
    out_row.append(&out_meter);
    out_row.append(&text(("BAL", "BAL"), "legend"));
    out_row.append(&bal_scale);
    out_row.append(&bal_value);
    source.append(&out_row);
    faces.append(&source);

    // Waveform screen and overview.
    let screen = gtk::Box::new(Vertical, 0);
    screen.add_css_class("screen");
    screen.set_overflow(gtk::Overflow::Hidden);
    screen.set_vexpand(true);
    let c = ctx.clone();
    let wave = area(
        200,
        if demo {
            ("Simulated waveform", "Forma d'onda simulata")
        } else {
            (
                "Waveform of the recording",
                "Forma d'onda della registrazione",
            )
        },
        move |cr, w, h| draw::wave(&c.tape.borrow(), cr, w, h),
    );
    wave.set_vexpand(true);
    screen.append(&wave);
    let c = ctx.clone();
    let overview = area(
        26,
        ("Take overview", "Panoramica della ripresa"),
        move |cr, w, h| draw::overview(&c.tape.borrow(), cr, w, h),
    );
    tip(
        &overview,
        (
            "Overview: click or drag to move the view",
            "Panoramica: clic o trascina per spostare la vista",
        ),
    );
    screen.append(&overview);
    // Scroll bar: the whole take reachable at any zoom.
    let hadj = gtk::Adjustment::new(0., 0., 1., 1., 1., 1.);
    let scrollbar = gtk::Scrollbar::new(Horizontal, Some(&hadj));
    scrollbar.add_css_class("take-scroll");
    tip(
        &scrollbar,
        (
            "Move along the take; the handle is the part on screen",
            "Scorri lungo la ripresa; la maniglia è la parte sullo schermo",
        ),
    );
    i18n::bind(&scrollbar, |w| {
        w.update_property(&[gtk::accessible::Property::Label(tr(
            "Waveform position",
            "Posizione nella forma d'onda",
        ))])
    });
    // Set from the timer; ignore those changes, act on the user's.
    let syncing = Rc::new(Cell::new(false));
    let (c, sy) = (ctx.clone(), syncing.clone());
    hadj.connect_value_changed(move |a| {
        if !sy.get() {
            c.tape
                .borrow_mut()
                .scroll_to(a.value().max(0.).round() as usize);
        }
    });
    screen.append(&scrollbar);

    // Tone controls, recording and playback, under the faces.
    let tone_panel = gtk::Box::new(Horizontal, 10);
    tone_panel.add_css_class("face");
    tone_panel.add_css_class("tone");
    let groups = gtk::Box::new(Horizontal, 10);
    groups.set_homogeneous(true);
    groups.set_hexpand(true);
    for which in 0..2 {
        groups.append(&tone_group(&ctx, which));
    }
    tone_panel.append(&groups);
    let hide = gtk::Button::from_icon_name("window-close-symbolic");
    hide.add_css_class("flat");
    hide.set_valign(gtk::Align::Start);
    tip(
        &hide,
        (
            "Hide the tone controls (EQ at the top, or Settings, shows them again). Their settings stay in effect.",
            "Nascondi i controlli di tono (EQ in alto, o Impostazioni, li mostra di nuovo). Le regolazioni restano attive.",
        ),
    );
    hide.set_action_name(Some("win.tone-panel"));
    tone_panel.append(&hide);
    let revealer = gtk::Revealer::new();
    revealer.set_child(Some(&tone_panel));
    revealer.set_reveal_child(tone_shown);
    let r = revealer.clone();
    tone_action.connect_activate(move |a, _| {
        let on = !a.state().and_then(|v| v.get::<bool>()).unwrap_or(true);
        a.set_state(&on.to_variant());
        r.set_reveal_child(on);
        if let Some(dir) = tone_file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = glib::file_set_contents(&tone_file, format!("tone {}\n", u8::from(on)).as_bytes());
    });
    deck.append(&revealer);
    deck.append(&screen);

    // Pointer: click to seek, drag to select, Shift+click to extend.
    let drag = gtk::GestureDrag::new();
    let anchor = Rc::new(Cell::new(0usize));
    let (c, a) = (ctx.clone(), anchor.clone());
    drag.connect_drag_begin(move |g, x, _| {
        let mut t = c.tape.borrow_mut();
        if t.mode == Mode::Rec {
            return;
        }
        let w = g.widget().map_or(1, |w| w.width()).max(1);
        let i = t.at(x / f64::from(w));
        let extend = g
            .current_event_state()
            .contains(gdk::ModifierType::SHIFT_MASK);
        if extend && t.can_edit() {
            let far = if i.abs_diff(t.selection.start) > i.abs_diff(t.selection.end)
                || t.selection.is_empty()
            {
                t.selection.start.min(t.pos)
            } else {
                t.selection.end
            };
            a.set(far);
            t.select(far, i);
        } else {
            a.set(i);
            t.seek(i);
            t.selection = i..i;
            if let Some(l) = &c.live {
                l.borrow_mut().reseek(&t);
            }
        }
    });
    let c = ctx.clone();
    drag.connect_drag_update(move |g, dx, _| {
        let mut t = c.tape.borrow_mut();
        if t.mode == Mode::Rec {
            return;
        }
        let (Some(w), Some((x, _))) = (g.widget(), g.start_point()) else {
            return;
        };
        let i = t.at((x + dx) / f64::from(w.width().max(1)));
        t.select(anchor.get(), i);
    });
    wave.add_controller(drag);
    // Wheel zooms around the pointer; Shift+wheel (or sideways) scrolls.
    let pointer = Rc::new(Cell::new(0.5));
    let motion = gtk::EventControllerMotion::new();
    let p = pointer.clone();
    motion.connect_motion(move |m, x, _| {
        let w = m.widget().map_or(1, |w| w.width()).max(1);
        p.set(x / f64::from(w));
    });
    wave.add_controller(motion);
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    let (c, p) = (ctx.clone(), pointer.clone());
    // Touchpads send small steps: zoom once per whole notch.
    let notches = Rc::new(Cell::new(0.));
    wheel.connect_scroll(move |ec, dx, dy| {
        let mut t = c.tape.borrow_mut();
        let state = ec.current_event_state();
        if state.contains(gdk::ModifierType::SHIFT_MASK) || dx != 0. {
            let step = (t.span() / 10).max(1) as f64;
            let d = if dx != 0. { dx } else { dy };
            t.scroll_by((d * step) as isize);
        } else {
            let n = notches.get() + dy;
            if n.abs() >= 1. {
                t.zoom_at(p.get(), if n < 0. { 1 } else { -1 });
                notches.set(0.);
            } else {
                notches.set(n);
            }
        }
        glib::Propagation::Stop
    });
    wave.add_controller(wheel);
    let nav = gtk::GestureDrag::new();
    let c = ctx.clone();
    let jump = move |g: &gtk::GestureDrag, x: f64| {
        let mut t = c.tape.borrow_mut();
        let w = g.widget().map_or(1, |w| w.width()).max(1);
        let n = t.len().max(t.span());
        t.center((x / f64::from(w) * n as f64).max(0.) as usize);
    };
    let j = jump.clone();
    nav.connect_drag_begin(move |g, x, _| j(g, x));
    nav.connect_drag_update(move |g, dx, _| {
        if let Some((x, _)) = g.start_point() {
            jump(g, x + dx)
        }
    });
    overview.add_controller(nav);

    // Keys.
    let rec = if demo {
        key(
            "media-record-symbolic",
            ("REC", "REC"),
            ("Record (simulated)", "Registra (simulato)"),
            (
                "Start a simulated recording at the end of the take  [R]",
                "Avvia una registrazione simulata in coda alla ripresa  [R]",
            ),
        )
    } else {
        key(
            "media-record-symbolic",
            ("REC", "REC"),
            ("Record", "Registra"),
            (
                "Record the selected source into a new WAV file  [R]",
                "Registra la sorgente scelta in un nuovo file WAV  [R]",
            ),
        )
    };
    rec.add_css_class("rec");
    let play = key(
        "media-playback-start-symbolic",
        ("PLAY", "PLAY"),
        ("Play (simulated)", "Riproduci (simulato)"),
        (
            "Simulated playback, no sound  [Space]",
            "Riproduzione simulata, senza audio  [Spazio]",
        ),
    );
    play.add_css_class("play");
    let pause = key(
        "media-playback-pause-symbolic",
        ("PAUSE", "PAUSA"),
        ("Pause", "Pausa"),
        ("Pause / resume  [Space]", "Pausa / riprendi  [Spazio]"),
    );
    let stop = key(
        "media-playback-stop-symbolic",
        ("STOP", "STOP"),
        ("Stop", "Stop"),
        if demo {
            (
                "Stop and return to the start  [Esc]",
                "Ferma e torna all'inizio  [Esc]",
            )
        } else {
            (
                "Stop recording: the WAV file is completed and kept  [Esc]",
                "Ferma la registrazione: il file WAV viene completato e conservato  [Esc]",
            )
        },
    );
    let start = key(
        "media-skip-backward-symbolic",
        ("START", "INIZIO"),
        ("Back to the start", "Torna all'inizio"),
        (
            "Back to the start: while playing, playback goes on from the beginning  [Home]",
            "Torna all'inizio: se sta suonando, la riproduzione continua dall'inizio  [Inizio]",
        ),
    );
    let rew = key(
        "media-seek-backward-symbolic",
        ("REW", "REW"),
        ("Rewind", "Riavvolgi"),
        (
            "Rewind at 8× (playback stops); again or STOP to halt  [Shift+←]",
            "Riavvolgi a 8× (la riproduzione si ferma); di nuovo o STOP per fermare  [Maiusc+←]",
        ),
    );
    rew.add_css_class("wind");
    let ffwd = key(
        "media-seek-forward-symbolic",
        ("FF", "FF"),
        ("Fast forward", "Avanti veloce"),
        (
            "Fast forward at 8× (playback stops); again or STOP to halt  [Shift+→]",
            "Avanti veloce a 8× (la riproduzione si ferma); di nuovo o STOP per fermare  [Maiusc+→]",
        ),
    );
    ffwd.add_css_class("wind");
    let zoom_out = key(
        "zoom-out-symbolic",
        ("ZOOM −", "ZOOM −"),
        ("Zoom out", "Riduci zoom"),
        (
            "Zoom out  [−  or  Ctrl+wheel]",
            "Riduci lo zoom  [−  o  Ctrl+rotella]",
        ),
    );
    let zoom_in = key(
        "zoom-in-symbolic",
        ("ZOOM +", "ZOOM +"),
        ("Zoom in", "Aumenta zoom"),
        (
            "Zoom in around the cursor or selection  [+  or  wheel on the track]",
            "Aumenta lo zoom attorno a cursore o selezione  [+  o  rotella sulla traccia]",
        ),
    );
    let cut = key(
        "edit-cut-symbolic",
        ("CUT", "TAGLIA"),
        ("Cut selection", "Taglia selezione"),
        (
            "Remove the selected range  [Delete]",
            "Elimina l'intervallo selezionato  [Canc]",
        ),
    );
    let undo = key(
        "edit-undo-symbolic",
        ("UNDO", "ANNULLA"),
        ("Undo cut", "Annulla taglio"),
        (
            "Restore the last cut  [Ctrl+Z]",
            "Ripristina l'ultimo taglio  [Ctrl+Z]",
        ),
    );
    let reset = key(
        "edit-clear-all-symbolic",
        ("RESET", "RESET"),
        ("Reset", "Reset"),
        if demo {
            ("Clear the simulated take", "Cancella la ripresa simulata")
        } else {
            (
                "Remove the take from the screen; you choose whether its file stays or goes to the Trash",
                "Togli la ripresa dallo schermo; scegli se il file resta o va nel Cestino",
            )
        },
    );
    if !demo {
        // Hooks run in order, so these replace the demo tooltips.
        tip(
            &play,
            (
                "Play the recording on the default output  [Space]",
                "Riproduci la registrazione sull'uscita predefinita  [Spazio]",
            ),
        );
        tip(
            &cut,
            (
                "Remove the selection. The recorded file stays whole: Save as writes the edited version  [Delete]",
                "Elimina la selezione. Il file registrato resta intero: Salva con nome scrive la versione modificata  [Canc]",
            ),
        );
    }
    let keys = gtk::Box::new(Horizontal, 18);
    group(
        &keys,
        ("TRANSPORT", "TRASPORTO"),
        &[&start, &rew, &rec, &play, &pause, &stop, &ffwd],
    );
    group(&keys, ("VIEW", "VISTA"), &[&zoom_out, &zoom_in]);
    group(&keys, ("EDIT", "MODIFICA"), &[&cut, &undo, &reset]);
    deck.append(&keys);
    for (k, a) in [
        (&rec, Act::Rec),
        (&play, Act::Play),
        (&pause, Act::Pause),
        (&stop, Act::Stop),
        (&start, Act::Home),
        (&rew, Act::Rew),
        (&ffwd, Act::Ffwd),
        (&zoom_out, Act::ZoomOut),
        (&zoom_in, Act::ZoomIn),
        (&cut, Act::Cut),
        (&undo, Act::Undo),
    ] {
        let c = ctx.clone();
        k.connect_clicked(move |_| c.act(a));
    }
    let (c, w) = (ctx.clone(), win.downgrade());
    let ask_reset = Rc::new(move || ask_reset(&c, w.upgrade().as_ref()));
    let r = ask_reset.clone();
    reset.connect_clicked(move |_| r());

    // Right click on the track: every transport, view and edit command.
    let actions = gtk::gio::SimpleActionGroup::new();
    let mut menu_items: Vec<(gtk::gio::SimpleAction, Option<gtk::Button>)> = vec![];
    for (name, act, button) in [
        ("rec", Act::RecToggle, Some(&rec)),
        ("play", Act::Play, Some(&play)),
        ("pause", Act::Pause, Some(&pause)),
        ("stop", Act::Stop, Some(&stop)),
        ("rew", Act::Rew, Some(&rew)),
        ("ffwd", Act::Ffwd, Some(&ffwd)),
        ("home", Act::Home, Some(&start)),
        ("end", Act::End, None),
        ("zoom-in", Act::ZoomIn, Some(&zoom_in)),
        ("zoom-out", Act::ZoomOut, Some(&zoom_out)),
        ("cut", Act::Cut, Some(&cut)),
        ("undo", Act::Undo, Some(&undo)),
    ] {
        let a = gtk::gio::SimpleAction::new(name, None);
        let c = ctx.clone();
        a.connect_activate(move |_, _| c.act(act));
        actions.add_action(&a);
        menu_items.push((a, button.cloned()));
    }
    let a = gtk::gio::SimpleAction::new("reset", None);
    let r = ask_reset.clone();
    a.connect_activate(move |_, _| r());
    actions.add_action(&a);
    menu_items.push((a, Some(reset.clone())));
    wave.insert_action_group("tape", Some(&actions));
    let popover = gtk::PopoverMenu::from_model(None::<&gtk::gio::MenuModel>);
    popover.set_parent(&wave);
    popover.set_has_arrow(false);
    popover.set_halign(gtk::Align::Start);
    let p = popover.clone();
    wave.connect_destroy(move |_| p.unparent());
    let right = gtk::GestureClick::new();
    right.set_button(gdk::BUTTON_SECONDARY);
    let (c, p) = (ctx.clone(), popover.clone());
    right.connect_pressed(move |_, _, x, y| {
        let recording = c.tape.borrow().mode == Mode::Rec;
        p.set_menu_model(Some(&track_menu(recording)));
        p.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        p.popup();
    });
    wave.add_controller(right);

    // Status line.
    let status = gtk::Box::new(Horizontal, 16);
    status.add_css_class("statusline");
    let hint = text(
        (
            "Click moves · drag selects · wheel zooms · Shift+wheel scrolls · right click: menu",
            "Clic sposta · trascina seleziona · rotella zoom · Maiusc+rotella scorre · tasto destro: menu",
        ),
        "",
    );
    hint.set_hexpand(true);
    hint.set_ellipsize(gtk::pango::EllipsizeMode::End);
    tip(
        &hint,
        (
            "Shift+click extends the selection. Keyboard: R record · Space play/pause · Esc stop · Shift+←/→ rewind/fast forward · Delete cut · Ctrl+Z undo · +/− zoom · ←/→ ±1 s · Home/End",
            "Maiusc+clic estende la selezione. Tastiera: R registra · Spazio play/pausa · Esc stop · Maiusc+←/→ riavvolgi/avanti veloce · Canc taglia · Ctrl+Z annulla · +/− zoom · ←/→ ±1 s · Inizio/Fine",
        ),
    );
    let selection = label("", "");
    let memo = if demo {
        text(
            (
                "Prototype · simulated audio, nothing is saved",
                "Prototipo · audio simulato, nulla viene salvato",
            ),
            "warn",
        )
    } else {
        let m = label("", "");
        m.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        m.set_max_width_chars(70);
        m.set_selectable(true);
        m
    };
    status.append(&hint);
    status.append(&selection);
    status.append(&memo);
    root.append(&status);

    // Keyboard, handled before focused buttons so Space always means play/pause.
    let keyboard = gtk::EventControllerKey::new();
    keyboard.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (c, w, lists) = (ctx.clone(), win.downgrade(), [src.clone(), chan.clone()]);
    keyboard.connect_key_pressed(move |ec, k, _, state| {
        // Keys typed in a popover (source list, settings) belong to it.
        if let Some(win) = w.upgrade()
            && ec.current_event().and_then(|e| e.surface()) != win.surface()
        {
            return glib::Propagation::Proceed;
        }
        // Leave the drop-downs alone while they have focus.
        if let Some(f) = w
            .upgrade()
            .and_then(|w| gtk::prelude::GtkWindowExt::focus(&w))
            && lists
                .iter()
                .any(|d| f.is_ancestor(d) || f == *d.upcast_ref::<gtk::Widget>())
        {
            return glib::Propagation::Proceed;
        }
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        use gdk::Key;
        let a = match k {
            Key::space => Act::Toggle,
            Key::r | Key::R if !ctrl => Act::RecToggle,
            Key::Escape => Act::Stop,
            Key::Delete | Key::BackSpace => Act::Cut,
            Key::x | Key::X if ctrl => Act::Cut,
            Key::z | Key::Z if ctrl => Act::Undo,
            Key::n | Key::N if ctrl => {
                new_track(&c, w.upgrade().as_ref());
                return glib::Propagation::Stop;
            }
            Key::plus | Key::equal | Key::KP_Add => Act::ZoomIn,
            Key::minus | Key::KP_Subtract => Act::ZoomOut,
            Key::Home => Act::Home,
            Key::End => Act::End,
            Key::Left if shift => Act::Rew,
            Key::Right if shift => Act::Ffwd,
            Key::Left => Act::Nudge(-1),
            Key::Right => Act::Nudge(1),
            _ => return glib::Propagation::Proceed,
        };
        c.act(a);
        glib::Propagation::Stop
    });
    win.add_controller(keyboard);

    // Choosing a source or channel (live). `filling` ignores the
    // notifications caused by rebuilding the lists.
    let filling = Rc::new(Cell::new(false));
    if !demo {
        let (c, f) = (ctx.clone(), filling.clone());
        src.connect_selected_notify(move |d| {
            if !f.get()
                && let Some(l) = &c.live
            {
                l.borrow_mut().choose(d.selected() as usize);
            }
        });
        let (c, f) = (ctx.clone(), filling.clone());
        chan.connect_selected_notify(move |d| {
            if !f.get()
                && let Some(l) = &c.live
            {
                let i = d.selected();
                l.borrow_mut()
                    .choose_channel(if i == 0 || i == gtk::INVALID_LIST_POSITION {
                        None
                    } else {
                        Some(i - 1)
                    });
            }
        });
        // Never close the window with a file half written, nor lose cuts
        // without asking.
        let closing = Rc::new(Cell::new(false));
        let (c, closing_) = (ctx.clone(), closing.clone());
        win.connect_close_request(move |w| {
            let closing = &closing_;
            let Some(l) = &c.live else {
                return glib::Propagation::Proceed;
            };
            if l.borrow().unsaved() && !closing.get() {
                let (w2, closing) = (w.clone(), closing.clone());
                confirm_discard(Some(w), move || {
                    closing.set(true);
                    w2.close();
                });
                return glib::Propagation::Stop;
            }
            l.borrow_mut().finish_blocking(&mut c.tape.borrow_mut());
            glib::Propagation::Proceed
        });
        // Closed from outside (kill, logout, Ctrl+C in a terminal): end the
        // file and release the source as the close button does, without
        // asking (nobody is there to answer). Unsaved cuts are dropped; the
        // recorded file itself is never changed by cuts.
        for sig in [1, 2, 15] {
            let (w, closing) = (win.downgrade(), closing.clone());
            glib_unix::unix_signal_add_local_once(sig, move || {
                closing.set(true);
                if let Some(w) = w.upgrade() {
                    w.close();
                }
            });
        }
        // Icon in the top bar, as FalcoMixer has; not for screenshots.
        if args.snapshot.is_none() {
            match tray::register(&win) {
                Ok(tray) => {
                    win.connect_destroy(move |_| {
                        let _ = &tray;
                    });
                }
                Err(e) => eprintln!("top bar icon: {e}"),
            }
        }
    }

    // UI refresh, 25 times a second.
    let weak = win.downgrade();
    let mut shown = (u32::MAX, Lang::En);
    let mut listed: (u64, Lang, String, u32) = (u64::MAX, Lang::En, String::new(), 0);
    let mut ticks = 0u32;
    let c = ctx.clone();
    glib::timeout_add_local(Duration::from_millis(1000 / RATE as u64), move || {
        if weak.upgrade().is_none() {
            return glib::ControlFlow::Break;
        }
        let mut t = c.tape.borrow_mut();
        let mut live = c.live.as_ref().map(|l| l.borrow_mut());
        if let Some(l) = live.as_deref_mut() {
            l.poll(&mut t);
            let cur = l.current().cloned();
            let key = (
                l.generation,
                i18n::lang(),
                cur.as_ref().map(|s| s.name.clone()).unwrap_or_default(),
                cur.as_ref().map_or(0, |s| s.channels),
            );
            if key != listed {
                filling.set(true);
                let items: Vec<String> = l
                    .sources
                    .iter()
                    .map(|s| format!("{} · {}", kind_name(s.kind), s.label))
                    .collect();
                let refs: Vec<&str> = items.iter().map(String::as_str).collect();
                names.splice(0, names.n_items(), &refs);
                let at = cur
                    .as_ref()
                    .and_then(|c| l.sources.iter().position(|s| s.name == c.name));
                src.set_selected(at.map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
                // Hovering shows the whole name of the chosen source.
                let hint = tr(
                    "Source for the next recording: inputs, what you hear on an output, or one application",
                    "Sorgente della prossima registrazione: ingressi, ciò che senti su un'uscita o una singola applicazione",
                );
                src.set_tooltip_text(Some(&match at.and_then(|i| items.get(i)) {
                    Some(full) => format!("{full}\n{hint}"),
                    None => hint.to_string(),
                }));
                let n = cur.as_ref().map_or(0, |s| s.channels);
                let mut ch = vec![format!("{} · {n}", tr("All", "Tutti"))];
                if n > 1 {
                    ch.extend((1..=n).map(|i| format!("{} {i}", tr("Channel", "Canale"))));
                }
                let refs: Vec<&str> = ch.iter().map(String::as_str).collect();
                channels.splice(0, channels.n_items(), &refs);
                chan.set_selected(l.pick().map_or(0, |p| p + 1));
                filling.set(false);
                name.set_text(cur.as_ref().map_or("—", |s| s.label.as_str()));
                name.set_tooltip_text(cur.as_ref().map(|s| s.label.as_str()));
                desc.set_text(cur.as_ref().map_or("", |s| kind_name(s.kind)));
                let accent = cur.as_ref().map_or(0, |s| live::accent(s.kind) as usize);
                for i in 1..3 {
                    set_class(&name, &format!("src-{i}"), i == accent);
                    set_class(&src, &format!("src-{i}"), i == accent);
                    set_class(&db, &format!("src-{i}"), i == accent);
                }
                listed = key;
            }
            // The mute button follows the system mute of an input, also
            // when GNOME or the keyboard key changes it.
            let muted = l.source_muted();
            if in_mute.is_active() != muted {
                in_mute.set_active(muted);
            }
            let system = l.system_input().is_some();
            if system != mute_system.get() {
                mute_system.set(system);
                let t = mute_tip(system);
                in_mute.set_tooltip_text(Some(tr(t.0, t.1)));
            }
            let (msg, warn) = live_status(l);
            memo.set_text(&msg);
            memo.set_tooltip_text(Some(&msg));
            set_class(&memo, "warn", warn);
            let capturing = l.capturing();
            src.set_sensitive(l.idle() && !l.sources.is_empty());
            chan.set_sensitive(l.idle() && cur.as_ref().is_some_and(|s| s.channels > 1));
            rec.set_sensitive(l.free() && l.fatal.is_none() && cur.is_some());
            let paused = t.mode == Mode::Pause;
            stop.set_sensitive(capturing || l.playing() || paused || t.wind != 0);
            let wind = l.idle() && l.take.is_some() && t.len() > 0;
            rew.set_sensitive(wind);
            ffwd.set_sensitive(wind);
            start.set_sensitive(l.can_play() && t.len() > 0);
            play.set_sensitive(l.can_play() && t.mode != Mode::Play);
            pause.set_sensitive(l.can_play() && (t.mode == Mode::Play || paused));
            open.set_sensitive(l.free());
            save_as.set_sensitive(l.can_play());
            let editable = l.can_edit(&t);
            cut.set_sensitive(editable && !t.selection.is_empty());
            undo.set_sensitive(editable && l.take.as_ref().is_some_and(|k| !k.undo.is_empty()));
            reset.set_sensitive(l.free() && (l.take.is_some() || t.len() > 0));
            new.set_sensitive(l.free() && (l.take.is_some() || t.len() > 0));
        } else if t.mode != Mode::Rec {
            t.source = src.selected();
        }
        if live.is_none() {
            start.set_sensitive(t.mode != Mode::Rec && t.len() > 0);
        }
        t.tick();
        let (rec_on, play_on) = (t.mode == Mode::Rec, t.mode == Mode::Play);
        let (word, class) = match t.mode {
            Mode::Stop => ("■ STOP", "stop"),
            Mode::Rec => ("● REC", "rec"),
            Mode::Play => ("▶ PLAY", "play"),
            Mode::Pause => (tr("❚❚ PAUSE", "❚❚ PAUSA"), "pause"),
        };
        state.set_text(word);
        for c in ["stop", "rec", "play", "pause"] {
            set_class(&state, c, c == class);
        }
        position.set_text(&clock(t.pos));
        let file_text = match &live {
            Some(l) => l.file_label(),
            None => Some(tr("Simulated take", "Ripresa simulata").to_string()),
        }
        .unwrap_or_else(|| tr("No file", "Nessun file").to_string());
        if file.text() != file_text {
            file.set_text(&file_text);
            file.set_tooltip_text(Some(&file_text));
        }
        totals.set_text(&format!(
            "{} {}  ZOOM ×{}",
            tr("LENGTH", "DURATA"),
            clock(t.len()),
            t.zoom
        ));
        if live.is_none() && (t.source, i18n::lang()) != shown {
            shown = (t.source, i18n::lang());
            let s = t.source as usize % SOURCES.len();
            name.set_text(SOURCES[s].0);
            desc.set_text(tr(SOURCES[s].1, SOURCES[s].2));
            for i in 1..SOURCES.len() {
                set_class(&name, &format!("src-{i}"), i == s);
                set_class(&src, &format!("src-{i}"), i == s);
                set_class(&db, &format!("src-{i}"), i == s);
            }
        }
        let level = t.readout();
        db.set_text(&if level > 0. {
            let v = 20. * level.log10();
            format!("{}{} dB", if v >= 0. { "+" } else { "" }, i18n::num(v, 1))
        } else {
            "−∞ dB".into()
        });
        if live.is_none() {
            src.set_sensitive(!rec_on);
            let edit = t.can_edit();
            for (k, on) in [
                (&rec, !t.busy()),
                (&play, !rec_on && !play_on && t.len() > 0),
                (&pause, play_on || t.mode == Mode::Pause),
                (&stop, t.mode != Mode::Stop || t.pos > 0),
                (&rew, !rec_on && t.len() > 0),
                (&ffwd, !rec_on && t.len() > 0),
                (&cut, edit && !t.selection.is_empty()),
                (&undo, edit && !t.undo.is_empty()),
                (&reset, edit && t.len() > 0),
                (&new, edit && t.len() > 0),
            ] {
                k.set_sensitive(on)
            }
        }
        zoom_out.set_sensitive(t.zoom > 1);
        zoom_in.set_sensitive(t.can_zoom_in());
        // The track menu offers what the keys offer.
        for (a, k) in &menu_items {
            a.set_enabled(k.as_ref().map_or(t.len() > 0, |k| k.is_sensitive()));
        }
        set_class(&rec, "on", rec_on);
        set_class(&play, "on", play_on);
        set_class(&pause, "on", t.mode == Mode::Pause);
        set_class(&rew, "on", t.wind < 0);
        set_class(&ffwd, "on", t.wind > 0);
        // REC blinks about once a second.
        ticks = ticks.wrapping_add(1);
        let blink = rec_on && (ticks / 12) % 2 == 1;
        set_class(&rec, "blink", blink);
        set_class(&state, "blink", blink);
        let (mut r, _, _) = reels.get();
        let speed = if t.wind != 0 {
            8. * f64::from(t.wind)
        } else if rec_on || play_on {
            1.
        } else {
            0.
        };
        let n = t.len() as f64;
        let wound = if rec_on {
            // A fresh tape: the right reel fills slowly while recording.
            n / (n + 90. * RATE as f64)
        } else if n > 0. {
            t.pos as f64 / n
        } else {
            0.
        };
        r.turn(wound, speed);
        let colour = match &live {
            Some(l) => l.current().map_or(0, |s| live::accent(s.kind) as usize),
            None => t.source as usize % SOURCES.len(),
        };
        reels.set((r, draw::ACCENT[colour], rec_on));
        selection.set_text(&if t.selection.is_empty() {
            tr("No selection", "Nessuna selezione").into()
        } else {
            let r = &t.selection;
            format!(
                "{} {} – {}  ({} s)",
                tr("Selection", "Selezione"),
                clock(r.start),
                clock(r.end),
                i18n::num(r.len() as f64 / RATE as f64, 2)
            )
        });
        {
            let (span, len) = (t.span() as f64, t.len().max(t.span()) as f64);
            if hadj.upper() != len || hadj.page_size() != span || hadj.value() != t.scroll as f64 {
                syncing.set(true);
                hadj.configure(
                    t.scroll as f64,
                    0.,
                    len,
                    (span / 10.).max(1.),
                    (span * 0.9).max(1.),
                    span,
                );
                syncing.set(false);
            }
            scrollbar.set_sensitive(len > span);
        }
        for a in [&wave, &overview, &meter, &out_meter, &led, &cassette] {
            a.queue_draw();
        }
        glib::ControlFlow::Continue
    });

    win.present();
    if let Some(path) = args.snapshot.clone() {
        // Wait for a laid-out frame (and, live, for the source list).
        let (w, app, tries) = (win.clone(), app.clone(), Cell::new(0));
        glib::timeout_add_local(Duration::from_millis(250), move || {
            tries.set(tries.get() + 1);
            if !demo && tries.get() < 6 {
                return glib::ControlFlow::Continue;
            }
            let result = save_png(&w, &path);
            if result.is_err() && tries.get() < 20 {
                return glib::ControlFlow::Continue;
            }
            match result {
                Ok(()) => println!("snapshot saved: {}", path.display()),
                Err(e) => eprintln!("snapshot failed: {e}"),
            }
            app.quit();
            glib::ControlFlow::Break
        });
    }
}

/// Render the window offscreen, for visual checks where screen capture is
/// not available (GNOME on Wayland does not allow it to other programs).
fn save_png(win: &gtk::ApplicationWindow, path: &std::path::Path) -> Result<(), String> {
    let (w, h) = (f64::from(win.width()), f64::from(win.height()));
    if !win.is_mapped() || w < 1. || h < 1. {
        return Err("window not drawn yet".into());
    }
    let paintable = gtk::WidgetPaintable::new(Some(win));
    let snap = gtk::Snapshot::new();
    paintable.snapshot(&snap, w, h);
    let node = snap.to_node().ok_or("empty window")?;
    let renderer = win.renderer().ok_or("no renderer")?;
    let texture = renderer.render_texture(
        &node,
        Some(&gtk::graphene::Rect::new(0., 0., w as f32, h as f32)),
    );
    texture.save_to_png(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_menu_reaches_every_action() {
        for recording in [false, true] {
            let m = track_menu(recording);
            let mut actions = vec![];
            for s in 0..m.n_items() {
                let sec = m
                    .item_link(s, "section")
                    .and_downcast::<gtk::gio::Menu>()
                    .unwrap();
                for i in 0..sec.n_items() {
                    let a = sec.item_attribute_value(i, "action", None).unwrap();
                    actions.push(a.get::<String>().unwrap());
                }
            }
            let want = [
                "rec", "play", "pause", "stop", "rew", "ffwd", "home", "end", "zoom-in",
                "zoom-out", "cut", "undo", "reset",
            ];
            assert_eq!(actions, want.map(|a| format!("tape.{a}")));
        }
    }
}
