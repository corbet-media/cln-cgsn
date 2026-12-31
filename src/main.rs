//! The `cgsn` command line: `run` and `declaration` via `cgs::cli::main`,
//! store/workflow commands via `cgs::cli::run_root`, and `schema` for `notification.message`.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use cgsn::generator::NotificationGenerator;

fn print_usage() {
    eprintln!(
        "usage: cgsn <command> [options]

generator commands:
  declaration
  run --order <file> --store <dir> --door <bundle> [--cai <folder> [--wait ...] [--cai-program <program>]] [--profiles <dir>]
  schema [--write | --check | <kind>]
  --version | -V

store & workflow commands (forwarded to cgs):
  all cgs root commands (info, read, list, find, parts, note, offer, pick, plan, heard, returns, send, approve, manifest, reasons, convert, propose, conform)"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["-h"] | ["--help"] | ["help"] => {
            print_usage();
            ExitCode::SUCCESS
        }
        ["schema", what] => cgs::cli::schema_command(what, cgsn::brief::schema_files, |kind| {
            cgsn::brief::schema_for(kind).map_err(|r| serde_json::to_string(&r).unwrap_or(r.reason))
        }),
        [cmd, ..] if cgs::cli::is_generator_command(cmd) => cgs::cli::main(NotificationGenerator),
        _ => ExitCode::from(cgs::cli::run_root(
            &args,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        )),
    }
}
