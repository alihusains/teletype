// Release builds on Windows are GUI subsystem: no console window behind the
// app. Debug builds keep the console for log output.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Lightweight accessibility probe: a freshly launched process evaluates
    // AXIsProcessTrusted() at its own launch, so it reflects a grant made
    // while the main app was already running (the in-process call is cached
    // at the original launch). Used by the running app to detect a runtime
    // grant without requiring a restart.
    if args.iter().any(|a| a == "--accessibility-trusted") {
        #[cfg(target_os = "macos")]
        {
            extern "C" {
                fn teletype_accessibility_trusted() -> i32;
            }
            // SAFETY: pure C function reading AXIsProcessTrusted(); no shared state.
            let granted = unsafe { teletype_accessibility_trusted() };
            println!("{granted}");
            // If --out <path> is given, also write the result there so a
            // parent that launched us detached (via `open`) can read it.
            if let Some(i) = args.iter().position(|a| a == "--out") {
                if let Some(path) = args.get(i + 1) {
                    let _ = std::fs::write(path, granted.to_string());
                }
            }
            std::process::exit(0);
        }
        #[cfg(not(target_os = "macos"))]
        {
            println!("1");
            std::process::exit(0);
        }
    }
    // §9.2 installer smoke: `teletype --self-test` runs the pipeline
    // headlessly and exits with the smoke's code, without starting the app.
    if teletype_desktop_lib::self_test::has_self_test_flag(&args) {
        // A GUI-subsystem build has no console of its own; attach to the
        // parent's so the smoke's stdout reaches CI.
        #[cfg(windows)]
        unsafe {
            let _ = windows::Win32::System::Console::AttachConsole(
                windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
            );
        }
        std::process::exit(teletype_desktop_lib::self_test::run());
    }

    // Teardown is marked from the RunEvent::Exit hook inside run(), before
    // AppState (and the Parakeet model) is dropped. Marking it here would run
    // after the drop, which is too late to prevent the Metal-device free at
    // exit.
    teletype_desktop_lib::run();
}
