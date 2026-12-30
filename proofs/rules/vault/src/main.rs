//! The vault: holds the key and the store, and answers the other parts.
use std::process::ExitCode;

fn main() -> ExitCode {
    if noeo_windows::own_id() == 0 || noeo_store::count(Vec::new()) > 0 {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
