//! The `chit` binary. The command is in lib.rs, so that the Python package
//! can run it too.

fn main() -> std::process::ExitCode {
    std::process::ExitCode::from(chit_cli::main(std::env::args_os()))
}
