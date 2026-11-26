mod service;

use std::process::ExitCode;

fn main() -> ExitCode {
    x2_host::run(service::Server)
}
