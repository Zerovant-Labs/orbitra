fn main() -> std::process::ExitCode {
    eprintln!("{}", orbitra_rail_common::DomainError::Unavailable);
    std::process::ExitCode::FAILURE
}
