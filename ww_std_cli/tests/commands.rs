//! The commands a binary linking `wire_weaver_cli` and this crate has, and the help of this crate's commands as the
//! book shows it (`docs/cli_*.md`).

use clap::{ColorChoice, Command};
use wire_weaver_cli::{cli::root_command, registry};
use ww_std_cli as _;

/// The commands this crate registers, each with a page `docs/cli_<name>.md`.
const OWN_COMMANDS: &[&str] = &["dfu", "counters", "report", "board", "pins"];

/// Columns the help is wrapped at.
const HELP_WIDTH: usize = 120;

/// Every command of `ww`, generic and standard library, in help order: nothing missing, nothing extra.
#[test]
fn generic_and_standard_library_commands_are_registered() {
    let names: Vec<&str> = registry::commands().into_iter().map(|c| c.name).collect();
    let expected = [
        "list",
        "usb-loopback",
        "api",
        "bus",
        "introspect",
        "call",
        "explain",
        "observe",
        "lifecycle",
        "arm",
        "hold",
        "stream",
        "sync",
        "dfu",
        "hub",
        "counters",
        "info",
        "report",
        "board",
        "pins",
        "elf",
        "config",
        "settings",
        #[cfg(target_os = "linux")]
        "udev",
    ];
    assert_eq!(names, expected);
}

/// `cmd` and its subcommands as the book shows them: no colour, a fixed width, and no values of the environment
/// variables, which would depend on the PC the test runs on.
fn plain(cmd: Command) -> Command {
    cmd.color(ColorChoice::Never)
        .term_width(HELP_WIDTH)
        .mut_args(|a| a.hide_env_values(true))
        .mut_subcommands(plain)
}

/// What `ww <path> --help` prints, trailing spaces cut.
fn help(path: &[&str]) -> String {
    let args = ["ww"].iter().chain(path).chain(&["--help"]);
    let error = plain(root_command())
        .try_get_matches_from(args)
        .expect_err("help ends the parse");
    assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
    let mut out = String::new();
    for line in error.render().to_string().lines() {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// The paths of `cmd` and of every subcommand its help lists, `cmd` first.
fn paths(cmd: &Command, parent: &[&str]) -> Vec<Vec<String>> {
    let mut path: Vec<String> = parent.iter().map(|&p| p.to_owned()).collect();
    path.push(cmd.get_name().to_owned());
    let mut all = vec![path.clone()];
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    for sub in cmd.get_subcommands() {
        if sub.get_name() != "help" && !sub.is_hide_set() {
            all.extend(paths(sub, &path));
        }
    }
    all
}

#[test]
fn book_output_cli_help() {
    let root = root_command();
    for name in OWN_COMMANDS {
        let command = root
            .find_subcommand(name)
            .unwrap_or_else(|| panic!("`ww {name}` is not registered"));
        let def = registry::find(name).expect("a command on the command line is registered");
        for path in paths(command, &[]) {
            let words: Vec<&str> = path.iter().map(String::as_str).collect();
            // `ww dfu flash` hands its arguments, `--help` included, to `ww chunky flash`: that help is chunky's
            if def.forwards.iter().any(|f| f.path == &words[1..]) {
                continue;
            }
            let file = words.join("_").replace('-', "_");
            book_outputs::check(&format!("cli/{file}.txt"), &help(&words));
        }
    }
}
