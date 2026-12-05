#![allow(dead_code)]

mod app;
mod config;
mod fs;
mod git;
mod jobs;
mod keys;
mod term;
mod theme;
mod ui;

use std::path::PathBuf;

use crate::app::App;
use crate::term::setup;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut root_arg: Option<String> = None;
    let mut config_path: Option<PathBuf> = None;
    let mut trace_frame = false;
    let mut trace_keys = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--config" => config_path = args.next().map(PathBuf::from),
            "--trace-frame" => trace_frame = true,
            "--trace-keys" => trace_keys = true,
            other if root_arg.is_none() => root_arg = Some(other.to_string()),
            _ => {}
        }
    }
    let root = root_arg
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let root = std::fs::canonicalize(&root).unwrap_or(root);

    let config = match config::load(config_path.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("mirador: {e}");
            std::process::exit(2);
        }
    };

    let (mut terminal, guard) = setup()?;
    let mut app = App::new(root, config);
    app.trace_frame = trace_frame;
    app.trace_keys = trace_keys;

    let result = run(&mut terminal, &mut app);

    drop(guard);
    term::restore_terminal();
    result
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> std::io::Result<()> {
    use ratatui::crossterm::event::{self, Event, KeyEventKind};

    loop {
        if app.quit {
            break;
        }
        let t0 = std::time::Instant::now();
        terminal.draw(|f| ui::draw(f, app))?;
        app.last_frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
        app.status_msg = None;
        app.tick();
        app.poll_jobs();

        let animating = app.modal_t > 0.0 && app.modal_t < 1.0;
        let timeout = if app.trace_frame || animating {
            std::time::Duration::from_millis(16)
        } else {
            std::time::Duration::from_millis(250)
        };
        if event::poll(timeout)? {
            if let Event::Key(k) = event::read()? {
                if k.kind == KeyEventKind::Press {
                    if app.trace_keys {
                        eprintln!("KEY {:?}", k);
                    }
                    app.on_key(k);
                }
            }
        }
    }
    Ok(())
}
