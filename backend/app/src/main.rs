// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    // `bydyk mcp` is what an assistant's app launches: a bridge to the
    // running Bydyk, not another Bydyk.
    if std::env::args().nth(1).as_deref() == Some(app::BRIDGE_ARGUMENT) {
        return app::assistant_bridge();
    }
    app::run();
    ExitCode::SUCCESS
}
