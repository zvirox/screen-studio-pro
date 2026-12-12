// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if matches!(std::env::args().nth(1).as_deref(), Some("--version" | "-V")) {
        println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
        return;
    }

    // Headless Starship MCP mode (API §7): JSON-RPC on stdout, no GUI boot.
    if std::env::args().any(|arg| arg == "--mcp") {
        screen_studio_pro_lib::starship_bridge::run_stdio_mcp();
        return;
    }

    screen_studio_pro_lib::run()
}
