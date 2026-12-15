fn main() -> std::process::ExitCode {
    match orbitra_sdk::foundation_status() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}", error.code());
            std::process::ExitCode::FAILURE
        }
    }
}
