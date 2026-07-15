//! CLI dispatch tests — verify subcommand routing and arg parsing.

use clap::Parser;

// We need to test our Cli type. Import directly from the crate.
use meper::cli::{Cli, Commands, SessionCommands};

#[test]
fn bare_run_no_subcommand() {
    let cli = Cli::try_parse_from(["meper"]).expect("bare run should parse");
    assert!(cli.command.is_none());
}

#[test]
fn server_subcommand() {
    let cli =
        Cli::try_parse_from(["meper", "server", "--session", "dev"]).expect("server should parse");
    match cli.command {
        Some(Commands::Server { session }) => assert_eq!(session, "dev"),
        _ => panic!("expected Server subcommand"),
    }
}

#[test]
fn server_default_session() {
    let cli = Cli::try_parse_from(["meper", "server"]).expect("server should parse");
    match cli.command {
        Some(Commands::Server { session }) => assert_eq!(session, "default"),
        _ => panic!("expected Server subcommand"),
    }
}

#[test]
fn client_subcommand() {
    let cli =
        Cli::try_parse_from(["meper", "client", "--session", "dev"]).expect("client should parse");
    match cli.command {
        Some(Commands::Client { session }) => assert_eq!(session, Some("dev".into())),
        _ => panic!("expected Client subcommand"),
    }
}

#[test]
fn client_no_session() {
    let cli = Cli::try_parse_from(["meper", "client"]).expect("client should parse");
    match cli.command {
        Some(Commands::Client { session }) => assert!(session.is_none()),
        _ => panic!("expected Client subcommand"),
    }
}

#[test]
fn session_list() {
    let cli = Cli::try_parse_from(["meper", "session", "list"]).expect("session list should parse");
    match cli.command {
        Some(Commands::Session(SessionCommands::List)) => {}
        _ => panic!("expected Session::List"),
    }
}

#[test]
fn session_attach() {
    let cli = Cli::try_parse_from(["meper", "session", "attach", "dev"])
        .expect("session attach should parse");
    match cli.command {
        Some(Commands::Session(SessionCommands::Attach { name })) => assert_eq!(name, "dev"),
        _ => panic!("expected Session::Attach"),
    }
}

#[test]
fn session_new() {
    let cli = Cli::try_parse_from(["meper", "session", "new", "myproject"])
        .expect("session new should parse");
    match cli.command {
        Some(Commands::Session(SessionCommands::New { name })) => assert_eq!(name, "myproject"),
        _ => panic!("expected Session::New"),
    }
}

#[test]
fn session_kill() {
    let cli = Cli::try_parse_from(["meper", "session", "kill", "dev"])
        .expect("session kill should parse");
    match cli.command {
        Some(Commands::Session(SessionCommands::Kill { name })) => assert_eq!(name, "dev"),
        _ => panic!("expected Session::Kill"),
    }
}

#[test]
fn help_output() {
    // --help should succeed but produce a help message, not a parsed command.
    let result = Cli::try_parse_from(["meper", "--help"]);
    // clap exits with a help message; try_parse_from returns Err for --help.
    assert!(result.is_err());
}

#[test]
fn version_output() {
    let result = Cli::try_parse_from(["meper", "--version"]);
    assert!(result.is_err());
}

#[test]
fn unknown_subcommand_errors() {
    let result = Cli::try_parse_from(["meper", "nonesuch"]);
    assert!(result.is_err());
}

#[test]
fn session_missing_name() {
    // session attach without a name should fail.
    let result = Cli::try_parse_from(["meper", "session", "attach"]);
    assert!(result.is_err());
}
