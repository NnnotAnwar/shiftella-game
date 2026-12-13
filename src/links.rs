//! The author's links (website, GitHub), shown in the main menu and the credits, and opening
//! them in the system's browser.
//!
//! Only these fixed `https` addresses can be opened: [`open`] takes a [`Link`], never a string,
//! so nothing a player types or a file holds ever reaches the opener.
//!
//! Invisible automation runs ([`crate::platform::automation_hidden`]) and unit tests never
//! start a browser: the click is only logged (`info  open url: …` in `shiftella.log`), which
//! is what the end-to-end test checks.

use std::process::Command;

/// One of the author's links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Website,
    GitHub,
}

impl Link {
    /// In the order they are shown.
    pub const ALL: [Link; 2] = [Link::Website, Link::GitHub];

    pub fn url(self) -> &'static str {
        match self {
            Link::Website => "https://anwar-os.com",
            Link::GitHub => "https://github.com/NnnotAnwar",
        }
    }

    /// The visible label (a name or address: the same in every language).
    pub fn label(self) -> &'static str {
        match self {
            Link::Website => "anwar-os.com",
            Link::GitHub => "GitHub",
        }
    }
}

/// Opens `link` in the default browser (macOS `open`, Windows `explorer`, elsewhere
/// `xdg-open`). In an invisible automation run or a unit test it only logs the click.
pub fn open(link: Link) -> Result<(), String> {
    let url = link.url();
    if cfg!(test) || crate::platform::automation_hidden() {
        crate::crashlog::info(&format!("open url: {url} (automation run: not opened)"));
        return Ok(());
    }
    match opener(url).spawn() {
        Ok(mut child) => {
            // reap it in the background (no zombie while the game runs)
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            crate::crashlog::info(&format!("open url: {url}"));
            Ok(())
        }
        Err(e) => {
            let msg = format!("can't open {url}: {e}");
            crate::crashlog::warn(&msg);
            Err(msg)
        }
    }
}

/// The command that hands `url` to the system's default browser.
fn opener(url: &str) -> Command {
    #[cfg(target_os = "macos")]
    {
        let mut c = Command::new("open");
        c.arg(url);
        c
    }
    #[cfg(target_os = "windows")]
    {
        // `explorer <url>` opens it in the default browser: no `cmd` (its parsing of `&` and
        // `^`), and `explorer` is a GUI program, so no console window flashes
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = Command::new("explorer");
        c.arg(url).creation_flags(CREATE_NO_WINDOW);
        c
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fixed_https_links() {
        for l in Link::ALL {
            assert!(l.url().starts_with("https://"), "{l:?}");
            assert!(!l.label().is_empty());
            // no spaces or shell metacharacters (they reach a command line)
            assert!(
                l.url()
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ":/.-".contains(c)),
                "{l:?}"
            );
        }
        assert_eq!(Link::Website.label(), "anwar-os.com");
        assert_eq!(Link::GitHub.url(), "https://github.com/NnnotAnwar");
    }

    #[test]
    fn a_test_never_starts_a_browser() {
        assert_eq!(open(Link::Website), Ok(()));
    }
}
