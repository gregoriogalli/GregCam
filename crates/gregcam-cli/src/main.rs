//! gregcam: strumento a riga di comando per provare i backend senza interfaccia.
//!
//!   gregcam list
//!   gregcam controls <camera>
//!   gregcam get <camera> <controllo>
//!   gregcam set <camera> <controllo> <valore>
//!   gregcam apply <camera> <profilo>
//!   gregcam json <camera>
//!   gregcam modes <camera>
//!   gregcam copy <da> <a>

use gregcam_core::{self as core, ControlId, ControlKind, ProfileStore};
use std::process::ExitCode;

fn usage() -> ExitCode {
    eprintln!(
        "uso:\n  gregcam list\n  gregcam controls <camera>\n  gregcam get <camera> <controllo>\n  \
         gregcam set <camera> <controllo> <valore>\n  gregcam apply <camera> <profilo>\n  gregcam json <camera>\n  gregcam modes <camera>\n  gregcam copy <da> <a>\n\n\
         <camera> e l'id mostrato da `list`, il suo numero (0, 1, ...) o il nickname dato nell'app"
    );
    ExitCode::from(2)
}

fn resolve_camera(arg: &str) -> Result<String, String> {
    let by_nickname = ProfileStore::load().unwrap_or_default().resolve_camera(arg);
    if by_nickname != arg {
        return Ok(by_nickname);
    }
    let cams = core::list_cameras().map_err(|e| e.to_string())?;
    if let Ok(i) = arg.parse::<usize>() {
        return cams.get(i).map(|c| c.id.clone()).ok_or(format!("nessuna camera numero {i}"));
    }
    Ok(arg.to_string())
}

fn control(arg: &str) -> Result<ControlId, String> {
    ControlId::parse(arg).ok_or_else(|| {
        let names: Vec<_> = ControlId::ALL.iter().map(|c| c.as_str()).collect();
        format!("controllo sconosciuto '{arg}'. Validi: {}", names.join(", "))
    })
}

fn run(args: &[String]) -> Result<(), String> {
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["list"] => {
            let cams = core::list_cameras().map_err(|e| e.to_string())?;
            if cams.is_empty() {
                println!("Nessuna webcam trovata.");
            }
            let store = ProfileStore::load().unwrap_or_default();
            for (i, c) in cams.iter().enumerate() {
                let ids = match (c.vendor_id, c.product_id) {
                    (Some(v), Some(p)) => format!(" [{v:04x}:{p:04x}]"),
                    _ => String::new(),
                };
                let nickname = store.nickname(&c.id).map(|n| format!("{n} - ")).unwrap_or_default();
                println!("{i}: {nickname}{}{ids}\n   {}", c.name, c.id);
            }
        }
        ["controls", cam] => {
            let cam = resolve_camera(cam)?;
            for c in core::controls(&cam).map_err(|e| e.to_string())? {
                let detail = match &c.kind {
                    ControlKind::Range { min, max, step, default } => {
                        format!("{min}..{max} passo {step} default {default}")
                    }
                    ControlKind::Bool { default } => format!("on/off default {}", *default as u8),
                    ControlKind::Menu { options, default } => {
                        let o: Vec<_> = options.iter().map(|o| format!("{}={}", o.value, o.key)).collect();
                        format!("[{}] default {default}", o.join(", "))
                    }
                };
                let ro = if c.read_only { " (sola lettura)" } else { "" };
                println!("{:<28} {:>7}   {detail}{ro}", c.id.as_str(), c.value);
            }
        }
        ["json", cam] => {
            let cam = resolve_camera(cam)?;
            let controls = core::controls(&cam).map_err(|e| e.to_string())?;
            println!("{}", serde_json::to_string_pretty(&controls).unwrap());
        }
        ["modes", cam] => {
            let cam = resolve_camera(cam)?;
            let modes = core::video_modes(&cam).map_err(|e| e.to_string())?;
            if let Some(b) = core::best_mode(&modes) {
                println!("Massima: {}x{} {} fps {}", b.width, b.height, b.fps.map(|f| format!("{f:.0}")).unwrap_or("?".into()), b.format);
            }
            for m in modes {
                println!("  {:>5}x{:<5} {:>5} fps  {}", m.width, m.height, m.fps.map(|f| format!("{f:.0}")).unwrap_or("?".into()), m.format);
            }
        }
        ["copy", from, to] => {
            let (from, to) = (resolve_camera(from)?, resolve_camera(to)?);
            let (values, errors) = core::copy_values(&from, &to).map_err(|e| e.to_string())?;
            for (id, v) in values {
                println!("{:<28} {v}", id.as_str());
            }
            for (id, e) in errors {
                eprintln!("{}: {e}", id.as_str());
            }
        }
        ["get", cam, ctl] => {
            let cam = resolve_camera(cam)?;
            println!("{}", core::get(&cam, control(ctl)?).map_err(|e| e.to_string())?);
        }
        ["set", cam, ctl, value] => {
            let cam = resolve_camera(cam)?;
            let value: i64 = value.parse().map_err(|_| format!("valore non numerico: {value}"))?;
            core::set(&cam, control(ctl)?, value).map_err(|e| e.to_string())?;
        }
        ["apply", cam, name] => {
            let cam = resolve_camera(cam)?;
            let store = ProfileStore::load().map_err(|e| e.to_string())?;
            let profile = store
                .for_camera(&cam)
                .find(|p| p.name == *name)
                .ok_or(format!("nessun profilo '{name}' per questa camera"))?;
            for (id, e) in core::apply(&cam, &profile.values).map_err(|e| e.to_string())? {
                eprintln!("{}: {e}", id.as_str());
            }
        }
        _ => return Err(String::new()),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.is_empty() => usage(),
        Err(e) => {
            eprintln!("errore: {e}");
            ExitCode::FAILURE
        }
    }
}
