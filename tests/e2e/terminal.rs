//! Terminal handling: leaving cleanly and fitting common sizes.

use crate::support::{
    app::{App, NOW_PLAYING, Options},
    terminal::{Key, output_contains},
};

#[test]
fn quitting_with_q_or_ctrl_c_restores_the_terminal() {
    for (index, key) in ["q", "ctrl-c"].into_iter().enumerate() {
        let mut app = App::signed_in(&format!("restore-terminal-{index}"), Options::default());
        app.wait_for_player();
        assert!(app.tui.is_on_alternate_screen());

        if key == "q" {
            app.tui.type_text("q");
        } else {
            app.tui.press(Key::CtrlC);
        }

        assert_eq!(app.tui.wait_for_exit(), 0, "{key}");
        assert!(
            !app.tui.is_on_alternate_screen(),
            "{key}: the alternate screen is left"
        );
        let output = app.tui.raw_output();
        for (sequence, meaning) in [
            ("\x1b[?2004l", "bracketed paste is turned off"),
            ("\x1b[?25h", "the cursor is shown again"),
        ] {
            assert!(output_contains(&output, sequence), "{key}: {meaning}");
        }
    }
}

#[test]
fn the_player_fits_small_terminals_and_survives_resizing() {
    let mut app = App::signed_in(
        "terminal-sizes",
        Options {
            rows: 24,
            cols: 80,
            ..Options::default()
        },
    );
    app.wait_for_player();
    // The hint line is drawn last, so waiting for it also waits out a
    // half-drawn frame.
    let screen = app.tui.wait_until(
        "the player at 80x24 with every key hint complete",
        |screen| screen.contains(NOW_PLAYING) && key_hints_are_complete(screen),
    );
    for detail in ["Night Roads", "Volume 50%", "Space play/pause", "q quit"] {
        assert!(screen.contains(detail), "{detail} fits at 80x24:\n{screen}");
    }

    for (rows, cols) in [(16, 44), (40, 140), (24, 80)] {
        app.tui.resize(rows, cols);
        app.tui.wait_until(
            &format!("the player at {cols}x{rows} with every key hint complete"),
            |screen| {
                screen.contains(NOW_PLAYING)
                    && screen.lines().count() == usize::from(rows)
                    && key_hints_are_complete(screen)
            },
        );
    }
    app.tui.type_text(" ");
    app.tui.wait_for_text("PAUSED");
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}

/// Every key hint the player can show, written out in full.
const PLAYER_KEY_HINTS: [&str; 8] = [
    "v queue",
    "/ search",
    "H home",
    "A artist",
    "b album",
    "Space play/pause",
    "p/n track",
    "q quit",
];

/// Whether the player's key-hint line shows `q quit` and only complete
/// hints, so none is cut short by the terminal edge.
fn key_hints_are_complete(screen: &str) -> bool {
    let Some(line) = screen.lines().rev().find(|line| line.contains('·')) else {
        return false;
    };
    let hints = line
        .trim_matches(|character: char| character == '│' || character.is_whitespace())
        .split(" · ")
        .collect::<Vec<_>>();
    hints.contains(&"q quit") && hints.iter().all(|hint| PLAYER_KEY_HINTS.contains(hint))
}
