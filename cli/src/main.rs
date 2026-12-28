mod app;
mod export;
mod git;
mod keys;
mod limita;
mod menu;
mod model;
mod patch;
mod stats;
mod ui;
mod updates;
mod vault;
mod viewer;

use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::time::Duration;

use crossterm::event::{self, Event, KeyEventKind};

const HELP: &str = "lcommit-recap [--memory] [--offline]
lcommit-recap export --json

--memory   Skip the credential store and database
--offline  Disable network access and release links
--version  Print version

export --json  Print daily commit counts and repository names for local tools";

#[derive(Default)]
struct Options {
    memory: bool,
    offline: bool,
}

fn parse_options() -> Option<Options> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [argument] = args.as_slice() {
        if argument == "--version" || argument == "-V" {
            println!("lcommit-recap {}", env!("CARGO_PKG_VERSION"));
            return None;
        }

        if argument == "--help" || argument == "-h" {
            println!("{HELP}");
            return None;
        }
    }

    let mut options = Options::default();
    for argument in args {
        match argument.to_str() {
            Some("--memory") => options.memory = true,
            Some("--offline") => options.offline = true,
            _ => {
                println!("{HELP}");
                std::process::exit(2);
            }
        }
    }

    Some(options)
}

fn main() -> io::Result<ExitCode> {
    if std::env::args_os().skip(1).eq(["export", "--json"]) {
        return Ok(export::run());
    }

    let Some(options) = parse_options() else {
        return Ok(ExitCode::SUCCESS);
    };

    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        eprintln!("Откройте в терминале / Run in an interactive terminal.");
        std::process::exit(1);
    }

    // Avoid leaking repository data in panic payloads, including worker errors.
    std::panic::set_hook(Box::new(|_| {
        ratatui::restore();
        eprintln!("Ошибка приложения / Application error.");
    }));

    let mut app = app::App::new(options.memory, options.offline);
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut app);
    ratatui::restore();
    result?;

    // Release the credential store and database lock before replacing the process.
    let handoff = app.updater.handoff.take();
    drop(app);
    if let Some(package) = handoff {
        package.install(options.memory)?;
    }

    Ok(ExitCode::SUCCESS)
}

fn poll_interval(app: &app::App) -> Duration {
    if app.viewer.as_ref().is_some_and(viewer::Viewer::loading) {
        return Duration::from_millis(12);
    }

    if app.animating() {
        return Duration::from_millis(30);
    }

    Duration::from_millis(100)
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut app::App) -> io::Result<()> {
    let mut redraw = true;
    let mut screen_fits = true;

    while !app.quit {
        let changed = app.update();
        if changed || redraw || app.animating() {
            terminal.draw(|frame| {
                let area = frame.area();
                app.resize(area.width, area.height);
                screen_fits = ui::fits(area);
                ui::draw(frame, app);
            })?;
            redraw = false;
        }

        let timeout = poll_interval(app);
        if !event::poll(timeout)? {
            continue;
        }

        match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if screen_fits || app::is_interrupt(key) {
                    app.key(key);
                }
            }
            Event::Resize(_, _) => {}
            _ => {
                continue;
            }
        }
        redraw = true;
    }

    Ok(())
}
