mod decode;
mod demo;
mod draw;
mod eq;
mod i18n;
mod live;
mod mp3;
mod pw;
mod tray;
mod ui;
mod wav;
use gtk4::{self as gtk, glib, prelude::*};
use i18n::{Lang, tr};
use std::{path::PathBuf, rc::Rc};

fn usage() -> &'static str {
    tr(
        "\
Usage: falcorecorder [--dir FOLDER] [--lang en|it] [--size WIDTHxHEIGHT] [FILE]
       falcorecorder --demo
       falcorecorder --list

  (no option)  record from PipeWire: inputs, outputs (what you hear), applications
  FILE         open an audio file to play and edit (WAV, MP3, FLAC, Ogg, M4A, AIFF)
  --demo       demo interface with SIMULATED audio, nothing is recorded
  --dir        folder for recordings (default: Music/FalcoRecorder)
  --list       print the sources PipeWire offers for recording and quit
  --lang       interface language for this session only (default: Settings,
               which follows FalcoMixer unless changed)
  --size       initial window size, for example 1366x768
  --snapshot   development: save the window as PNG and quit",
        "\
Uso: falcorecorder [--dir CARTELLA] [--lang en|it] [--size LARGHEZZAxALTEZZA] [FILE]
     falcorecorder --demo
     falcorecorder --list

  (nessuna)    registra da PipeWire: ingressi, uscite (ciò che senti), applicazioni
  FILE         apre un file audio da ascoltare e modificare (WAV, MP3, FLAC, Ogg, M4A, AIFF)
  --demo       interfaccia dimostrativa con audio SIMULATO, nulla viene registrato
  --dir        cartella delle registrazioni (predefinita: Musica/FalcoRecorder)
  --list       mostra le sorgenti registrabili offerte da PipeWire ed esce
  --lang       lingua dell'interfaccia solo per questa sessione (predefinita:
               Impostazioni, che seguono FalcoMixer se non modificate)
  --size       dimensione iniziale della finestra, ad esempio 1366x768
  --snapshot   sviluppo: salva la finestra in PNG ed esce",
    )
}

/// Pre-release name shown in About, matching the RPM release.
pub const STAGE: &str = "Alpha 2";

#[derive(Debug, PartialEq)]
pub struct Args {
    pub demo: bool,
    pub list: bool,
    pub dir: Option<PathBuf>,
    pub size: (i32, i32),
    pub snapshot: Option<PathBuf>,
    pub lang: Option<Lang>,
    /// Audio file to open at start.
    pub open: Option<PathBuf>,
}

fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut args = Args {
        demo: false,
        list: false,
        dir: None,
        size: (1040, 660),
        snapshot: None,
        lang: None,
        open: None,
    };
    let need = |what: &str| format!("{what} {}", tr("needs a value", "richiede un valore"));
    while let Some(a) = it.next() {
        match a.as_str() {
            "--demo" => args.demo = true,
            "--list" => args.list = true,
            "--dir" => args.dir = Some(it.next().ok_or(need("--dir"))?.into()),
            "--snapshot" => args.snapshot = Some(it.next().ok_or(need("--snapshot"))?.into()),
            "--lang" => {
                args.lang = match it.next().ok_or(need("--lang"))?.as_str() {
                    "en" => Some(Lang::En),
                    "it" => Some(Lang::It),
                    _ => return Err(tr("--lang: use en or it", "--lang: usare en o it").into()),
                }
            }
            "--size" => {
                let v = it.next().ok_or(need("--size"))?;
                let n = |s: &str| s.parse::<i32>().ok().filter(|n| (200..=8000).contains(n));
                args.size = v
                    .split_once('x')
                    .and_then(|(w, h)| Some((n(w)?, n(h)?)))
                    .ok_or(tr(
                        "--size: expected WIDTHxHEIGHT between 200 and 8000",
                        "--size: atteso LARGHEZZAxALTEZZA fra 200 e 8000",
                    ))?;
            }
            "-h" | "--help" => return Err(String::new()),
            // A file (from "Open with" too); "--" lets a name start with "-".
            "--" => {
                if let Some(f) = it.next() {
                    args.open = Some(f.into());
                }
            }
            other if !other.starts_with('-') && args.open.is_none() => {
                args.open = Some(other.into());
            }
            other => {
                return Err(format!(
                    "{}: {other}",
                    tr("unknown argument", "argomento sconosciuto")
                ));
            }
        }
    }
    if args.demo && (args.list || args.dir.is_some() || args.open.is_some()) {
        return Err(tr(
            "--list, --dir and files are for real recording, not --demo",
            "--list, --dir e i file valgono per la registrazione reale, non con --demo",
        )
        .into());
    }
    Ok(args)
}

/// `--list`: wait briefly for the registry and print what can be recorded.
fn list() -> glib::ExitCode {
    let h = pw::spawn();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    let (mut sources, mut default) = (vec![], None);
    while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
        match h.events.recv_timeout(left) {
            Ok(pw::Event::Sources(v)) => sources = v,
            Ok(pw::Event::Default(d)) => default = d,
            Ok(pw::Event::Fatal(e)) => {
                eprintln!("PipeWire: {e}");
                return glib::ExitCode::FAILURE;
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    for s in &sources {
        let star = if default.as_ref() == Some(&s.name) {
            "*"
        } else {
            " "
        };
        println!(
            "{star} {:<13} {} ch  {}  [{}]",
            ui::kind_name(s.kind),
            s.channels,
            s.label,
            s.name
        );
    }
    if sources.is_empty() {
        println!(
            "{}",
            tr("No recordable sources.", "Nessuna sorgente registrabile.")
        );
    } else {
        println!(
            "\n* {}",
            tr("system default input", "ingresso predefinito del sistema")
        );
    }
    glib::ExitCode::SUCCESS
}

fn main() -> glib::ExitCode {
    // Saved choice, or FalcoMixer's language, or English.
    i18n::set(i18n::Paths::user().resolve());
    let args = match parse(std::env::args().skip(1)) {
        Ok(a) => Rc::new(a),
        Err(e) if e.is_empty() => {
            println!("{}", usage());
            return glib::ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("falcorecorder: {e}\n\n{}", usage());
            return glib::ExitCode::from(2);
        }
    };
    if let Some(l) = args.lang {
        i18n::set(l);
    }
    if args.list {
        return list();
    }
    let app = gtk::Application::builder()
        .application_id(if args.demo {
            "io.github.markhawks.FalcoRecorder.Demo"
        } else {
            pw::APP_ID
        })
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        // Installed by the RPM in the hicolor theme.
        gtk::Window::set_default_icon_name(pw::APP_ID);
        ui::build(app, &args)
    });
    app.run_with_args(&["falcorecorder"])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> Result<Args, String> {
        parse(s.split_whitespace().map(String::from))
    }
    #[test]
    fn arguments() {
        let live = p("").unwrap();
        assert!(!live.demo && !live.list && live.dir.is_none());
        assert_eq!(p("--demo").unwrap().size, (1040, 660));
        assert_eq!(p("--dir /tmp/x").unwrap().dir, Some("/tmp/x".into()));
        assert!(p("--demo --list").is_err());
        let a = p("--demo --size 1366x768 --snapshot a.png").unwrap();
        assert_eq!(a.size, (1366, 768));
        assert_eq!(a.snapshot, Some("a.png".into()));
        assert!(p("--demo --size 10x10").is_err());
        assert!(p("--demo --live").is_err());
        assert_eq!(p("--demo --lang it").unwrap().lang, Some(Lang::It));
        assert!(p("--demo --lang fr").is_err());
        assert_eq!(p("--help").unwrap_err(), "");
        assert_eq!(p("song.mp3").unwrap().open, Some("song.mp3".into()));
        assert_eq!(p("-- -odd.wav").unwrap().open, Some("-odd.wav".into()));
        assert!(p("a.wav b.wav").is_err());
        assert!(p("--demo a.wav").is_err());
    }
}
