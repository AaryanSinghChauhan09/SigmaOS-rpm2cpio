//! sigmaos-rpm2cpio — rpm2cpio(1)-compatible CLI.
//!
//! Writes the (decompressed) cpio archive payload of an RPM file to
//! stdout, suitable for piping into `cpio -i` or `bsdtar -x`.

use sigmaos_rpm2cpio::{extract, ComponentError};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

const USAGE: &str = "rpm2cpio [OPTIONS] FILE
Extract the cpio payload of an RPM package to stdout.

Options:
  -h, --help    show this help
  -V, --version show version
";

fn main() -> ExitCode {
    let mut files = Vec::new();
    for a in env::args().skip(1) {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("rpm2cpio 0.1.0 (SigmaOS)");
                return ExitCode::SUCCESS;
            }
            _ if a.starts_with('-') => {
                eprintln!("rpm2cpio: unknown option: {a}");
                return ExitCode::from(1);
            }
            _ => files.push(a),
        }
    }
    if files.len() != 1 {
        eprint!("{USAGE}");
        return ExitCode::from(1);
    }
    let data = match fs::read(&files[0]) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("rpm2cpio: {}: {e}", files[0]);
            return ExitCode::from(1);
        }
    };
    match extract(&data) {
        Ok(cpio) => {
            let mut out = io::stdout().lock();
            if out.write_all(&cpio).is_err() {
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(ComponentError::Io(e)) => {
            eprintln!("rpm2cpio: {e}");
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("rpm2cpio: {}: {e}", files[0]);
            ExitCode::from(1)
        }
    }
}
