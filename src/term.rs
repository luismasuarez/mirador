//! Terminal lifecycle, color detection and keyboard enhancement.

use std::io;

use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::crossterm::event::{
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::cursor::Show;

pub fn truecolor_supported() -> bool {
    if let Ok(v) = std::env::var("COLORTERM") {
        if v == "truecolor" || v == "24bit" {
            return true;
        }
    }
    if let Ok(term) = std::env::var("TERM") {
        let t = term.to_ascii_lowercase();
        for hint in ["kitty", "ghostty", "wezterm", "direct", "truecolor", "alacritty"] {
            if t.contains(hint) {
                return true;
            }
        }
    }
    false
}

pub fn no_color() -> bool {
    std::env::var_os("NO_COLOR").is_some()
}

/// Enables raw mode, alternate screen and (when supported) keyboard enhancement.
/// Returns a guard that restores everything on drop, including on panic.
pub fn setup() -> io::Result<(ratatui::DefaultTerminal, TermGuard)> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let mut guard = TermGuard {
        stdout,
        keyboard_enhanced: false,
    };
    // Try to push keyboard enhancement flags; ignore failure (unsupported terminal).
    if execute!(
        guard.stdout,
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    )
    .is_ok()
    {
        guard.keyboard_enhanced = true;
    }
    let terminal = ratatui::init();
    Ok((terminal, guard))
}

pub struct TermGuard {
    pub stdout: io::Stdout,
    pub keyboard_enhanced: bool,
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        if self.keyboard_enhanced {
            let _ = execute!(self.stdout, PopKeyboardEnhancementFlags);
        }
        let _ = execute!(self.stdout, LeaveAlternateScreen);
        let _ = execute!(self.stdout, Show);
        let _ = disable_raw_mode();
    }
}

pub fn restore_terminal() {
    ratatui::restore();
}
