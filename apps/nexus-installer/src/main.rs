#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod handoff;
mod scroll;
#[cfg(windows)]
mod ui;
mod uninstall;

fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let silent = arguments.iter().any(|arg| arg == "--silent");
    let args = match engine::Arguments::parse(arguments) {
        Ok(args) => args,
        Err(error) => {
            #[cfg(windows)]
            if !silent {
                ui::fatal(&error);
            }
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    if args.help {
        println!(
            "Nexus Setup: [--dir PATH] [--no-desktop]\nSilent: --silent --accept-license --dir PATH [--no-desktop]\nUI smoke: --auto-install --accept-license --dir PATH"
        );
        return;
    }
    if args.uninstall {
        match uninstall::relocate(&args) {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => {
                if !args.silent {
                    #[cfg(windows)]
                    ui::fatal(&error);
                }
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
    }
    if args.silent {
        if let Some(path) = &args.ready_file
            && let Err(error) = handoff::acknowledge(path)
        {
            eprintln!("{error}");
            std::process::exit(1);
        }
        if let Some(pid) = args.wait_pid
            && let Err(error) = handoff::wait(pid)
        {
            eprintln!("{error}");
            std::process::exit(1);
        }
        let result = if args.uninstall {
            uninstall::remove(&args.directory, args.erase_data, |event| {
                println!("{event:?}")
            })
        } else {
            engine::install_mode(&args.directory, args.desktop, args.update, |event| {
                println!("{event:?}")
            })
        };
        match result {
            Ok(result) => {
                println!("Completed; log: {}", result.log.display());
                uninstall::cleanup_relocated(args.relocated);
                std::process::exit(if result.restart { 3010 } else { 0 });
            }
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
    }
    #[cfg(windows)]
    {
        let relocated = args.relocated;
        let result = ui::run(args);
        uninstall::cleanup_relocated(relocated);
        if let Err(error) = result {
            ui::fatal(&error);
            std::process::exit(1);
        }
    }
}
