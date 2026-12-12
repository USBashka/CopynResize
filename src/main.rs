#![windows_subsystem = "windows"]
mod artwork;
#[cfg(test)]
mod checks;
mod codec;
mod edits;
mod locale;
mod model;
mod preview;
mod shell;
mod ui;
mod worker;
use crate::locale::tr;
use model::Selection;
use std::{env, path::PathBuf};

fn run() -> Result<(), String> {
    locale::activate(model::Settings::read().ui.language);
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let option = args
        .first()
        .and_then(|a| a.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let source = match option.as_str() {
        "--install" | "--uninstall" => {
            return shell::register(option == "--install").map_err(|e| e.to_string())
        }
        "--folder" if args.len() == 2 => Some(Selection::Folder(args[1].clone())),
        "--selection" | "-embedding" | "/embedding" => {
            let Some(paths) = shell::receive_selection().map_err(|e| e.to_string())? else {
                return Ok(());
            };
            Some(Selection::Photos(paths))
        }
        "" => None,
        _ if args.iter().all(|p| model::photo(p)) => Some(Selection::Photos(
            args.into_iter()
                .map(std::path::absolute)
                .collect::<Result<_, _>>()
                .map_err(|e| e.to_string())?,
        )),
        _ if args.len() == 1 => Some(Selection::Folder(args[0].clone())),
        _ => return Err(tr("Выберите одну папку или несколько фотографий.").into()),
    };
    rusterize::run_app(ui::App::new(source)).map_err(|e| e.to_string())
}
fn main() {
    if let Err(e) = run() {
        shell::message(&e);
        std::process::exit(1);
    }
}
