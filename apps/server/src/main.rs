//! Runs the Laravel Rust API or one of its standard console commands.

fn main() -> std::process::ExitCode {
    match lexora_server::application() {
        Ok(app) => app.run(),
        Err(error) => {
            eprintln!("Cannot start Lexora: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
