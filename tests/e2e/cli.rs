//! The command-line contract: commands that print and exit without opening the
//! terminal interface.

use std::process::{Command, Output};

fn spotify_tui(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_spotify-tui"))
        .args(arguments)
        .output()
        .expect("spotify-tui should run")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn help_and_version_describe_the_installed_binary() {
    for flag in ["--help", "-h"] {
        let output = spotify_tui(&[flag]);
        assert_eq!(output.status.code(), Some(0), "{flag}: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("Usage:"), "{flag} prints usage: {text}");
        assert!(
            text.contains("spotify-tui auth"),
            "{flag} lists auth: {text}"
        );
        assert!(text.contains("spotify-tui catalog-auth"), "{flag}: {text}");
    }
    for flag in ["--version", "-V"] {
        let output = spotify_tui(&[flag]);
        assert_eq!(output.status.code(), Some(0), "{flag}: {}", stderr(&output));
        assert!(
            stdout(&output).starts_with(&format!("spotify-tui {}", env!("CARGO_PKG_VERSION"))),
            "{flag} prints the package version: {}",
            stdout(&output)
        );
    }
}

#[test]
fn unknown_commands_and_stray_arguments_are_usage_errors() {
    let output = spotify_tui(&["bogus"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("unknown command 'bogus'; run spotify-tui --help"),
        "{}",
        stderr(&output)
    );
    assert!(stdout(&output).is_empty(), "nothing is printed on stdout");

    let output = spotify_tui(&["catalog-auth", "extra"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("command 'catalog-auth' does not accept arguments"),
        "{}",
        stderr(&output)
    );
}

#[cfg(unix)]
mod with_sandbox {
    use std::fs;

    use crate::support::{
        app::{lifecycle_call, run_cli},
        sandbox::{Sandbox, StoredToken, free_port, standard_config},
    };

    use super::{stderr, stdout};

    #[test]
    fn catalog_auth_without_a_client_id_explains_what_to_configure() {
        let sandbox = Sandbox::new("cli-catalog-auth-unconfigured");
        sandbox.write_config("version = 1\n");

        let output = run_cli(&sandbox, &["catalog-auth"]);

        assert_eq!(output.status.code(), Some(1));
        assert!(
            stderr(&output).contains(
                "Spotify catalogue is not configured; add [spotify_api] client_id to config.toml"
            ),
            "{}",
            stderr(&output)
        );
        assert!(
            sandbox.stand_in_calls().is_empty(),
            "no browser or service is started"
        );
    }

    #[test]
    fn a_malformed_config_stops_startup_and_names_the_line() {
        let sandbox = Sandbox::new("cli-malformed-config");
        sandbox.write_config("version = 1\ntheme = \"midnight\"\ntheme = \"spotify\"\n");

        let output = run_cli(&sandbox, &[]);

        assert_eq!(output.status.code(), Some(1));
        let message = stderr(&output);
        assert!(message.contains("could not parse"), "{message}");
        assert!(
            message.contains("line 3"),
            "the duplicate key's line: {message}"
        );
        assert!(
            sandbox.stand_in_calls().is_empty(),
            "Spotifyd is not started for a config that cannot load: {:?}",
            sandbox.stand_in_calls()
        );
    }

    #[test]
    fn an_explicit_config_path_must_exist() {
        let mut sandbox = Sandbox::new("cli-missing-config-override");
        let missing = sandbox.root().join("missing.toml");
        sandbox.set_env("SPOTIFY_TUI_CONFIG", &missing);

        let output = run_cli(&sandbox, &[]);

        assert_eq!(output.status.code(), Some(1));
        assert!(
            stderr(&output).contains("could not read config file"),
            "{}",
            stderr(&output)
        );
        assert!(!missing.exists(), "a mistyped path is not created");
    }

    #[test]
    fn spotifyd_sign_in_forwards_arguments_then_restarts_the_daemon() {
        let sandbox = Sandbox::new("cli-auth-success");

        let output = run_cli(&sandbox, &["auth", "--", "--oauth-port", "8898"]);

        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert!(stdout(&output).contains("Spotifyd authentication complete."));
        assert!(stdout(&output).contains("Spotifyd is running with the new authentication."));
        let config = sandbox.spotifyd_config_path();
        assert_eq!(
            sandbox.stand_in_calls(),
            vec![
                format!(
                    "spotifyd --config-path {} authenticate --oauth-port 8898",
                    config.display()
                ),
                lifecycle_call(true),
            ]
        );
    }

    #[test]
    fn a_failed_spotifyd_sign_in_is_reported_and_changes_nothing() {
        let sandbox = Sandbox::new("cli-auth-failure");
        let config = standard_config(free_port(), false);
        sandbox.write_config(&config);
        sandbox.write_token(&StoredToken::valid("access-keep", "refresh-keep"));
        let token = fs::read(sandbox.token_path()).expect("token is readable");
        sandbox.fail_stand_in("spotifyd", 3, "authorization cancelled by the user");

        let output = run_cli(&sandbox, &["auth"]);

        assert_eq!(output.status.code(), Some(1));
        let message = stderr(&output);
        assert!(message.contains("authenticate exited with"), "{message}");
        assert!(
            message.contains("authorization cancelled by the user"),
            "Spotifyd's own explanation reaches the user: {message}"
        );
        assert!(
            !sandbox
                .stand_in_calls()
                .iter()
                .any(|call| !call.starts_with("spotifyd ")),
            "the running daemon is not restarted after a failed sign-in: {:?}",
            sandbox.stand_in_calls()
        );
        assert_eq!(sandbox.read_config(), config);
        assert_eq!(fs::read(sandbox.token_path()).unwrap(), token);
    }
}
