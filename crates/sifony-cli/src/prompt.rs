//! Minimal zero-dependency interactive prompt helpers for TTY sessions.

use std::io::{self, IsTerminal, Write};

pub fn is_interactive(yes_flag: bool) -> bool {
    !yes_flag && io::stdin().is_terminal() && io::stdout().is_terminal()
}

pub fn confirm(question: &str, default_yes: bool) -> bool {
    let hint = if default_yes { "[Y/n]" } else { "[y/N]" };
    print!("{question} {hint} ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    match io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => return false,
        Ok(_) => {}
    }
    let ans = line.trim().to_ascii_lowercase();
    if ans.is_empty() {
        return default_yes;
    }
    matches!(ans.as_str(), "y" | "yes")
}
