//! Editing Spotifyd's queue over its authenticated local control protocol.

use crate::support::{
    app::{App, Options},
    terminal::Key,
};

#[test]
fn queue_edits_apply_on_spotifyd_and_a_refused_edit_does_not_block_later_ones() {
    let mut app = App::signed_in("queue-edits", Options::default());
    app.wait_for_player();
    app.daemon().set_queue(&[
        ("spotify:track:q1", "Queued One"),
        ("spotify:track:q2", "Queued Two"),
        ("spotify:track:q3", "Queued Three"),
    ]);

    app.tui.type_text("v");
    app.tui
        .wait_for_all(&["Queue — added tracks", "3 added tracks", "Queued Three"]);

    // Move the first track down one place.
    app.tui.type_text("J");
    app.tui.wait_until("the move to be applied", |screen| {
        screen.find("Queued Two") < screen.find("Queued One")
    });
    assert_eq!(
        app.daemon().queue_names(),
        ["Queued Two", "Queued One", "Queued Three"]
    );

    // Another client changed the queue first: the edit is refused.
    app.daemon().refuse_next_queue_edit();
    app.tui.type_text("d");
    app.tui
        .wait_for_all(&["the queue changed", "Press R to reload"]);
    assert_eq!(app.daemon().queue_names().len(), 3, "nothing was removed");

    // Reloading recovers, and the next edit goes through.
    app.tui.type_text("R");
    app.tui.wait_for_absence("the queue changed");
    // Edits are ignored until the reload is acknowledged.
    app.tui.wait_for_absence("Loading/updating queue");
    app.tui.type_text("d");
    app.tui.wait_for_text("2 added tracks");
    assert_eq!(app.daemon().queue_names().len(), 2);

    // Clearing asks first; cancelling keeps the queue.
    app.tui.type_text("c");
    app.tui.wait_for_text("Clear added tracks? y confirm");
    app.tui.type_text("n");
    app.tui.wait_for_absence("Clear added tracks?");
    assert_eq!(app.daemon().queue_names().len(), 2);
    app.tui.type_text("c");
    app.tui.wait_for_text("Clear added tracks?");
    app.tui.type_text("y");
    app.tui.wait_for_text("No added tracks");
    assert!(app.daemon().queue_names().is_empty());

    app.tui.press(Key::Escape);
    app.tui.wait_for_text("Volume 50%");
    app.tui.type_text("q");
    assert_eq!(app.tui.wait_for_exit(), 0);
}
