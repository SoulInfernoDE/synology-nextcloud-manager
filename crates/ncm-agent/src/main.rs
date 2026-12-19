//! `ncmanager`: one program for all roles.
//!
//! - `serve`               API server on the package's Unix socket
//! - `cgi`                 DSM gateway (run as `api.cgi`)
//! - `helper`              root helper (run by the DSM task)
//! - `retire`              ask the helper to remove its DSM task
//! - `call '<json>'`       send one request to the helper (tests, support)
//! - `openapi`             print the OpenAPI document
//! - `task-script <sha>`   print the DSM task script
//! - `version`

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use ncm_agent::app::{App, DsmPasswordCheck, SocketHelper};
use ncm_agent::state::Paths;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    // A CGI is started by name with the request in the environment.
    let invoked = args.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_default();
    let command = if invoked == "api.cgi" || std::env::var_os("GATEWAY_INTERFACE").is_some() && args.len() == 1 {
        "cgi".to_string()
    } else {
        args.get(1).cloned().unwrap_or_default()
    };
    match command.as_str() {
        "serve" => {
            let paths = Paths::from_env();
            if let Err(e) = paths.create() {
                eprintln!("data folder: {e}");
                return ExitCode::FAILURE;
            }
            let app = Arc::new(App::new(paths.clone(), Box::new(SocketHelper), Box::new(DsmPasswordCheck)));
            ncm_agent::engine::drift_loop(Arc::clone(&app));
            ncm_agent::engine::backup_loop(Arc::clone(&app));
            let runtime = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("runtime: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match runtime.block_on(ncm_agent::serve(app, &paths.socket())) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("serve: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "cgi" => {
            let paths = Paths::from_env();
            ExitCode::from(u8::try_from(ncm_agent::cgi::run(&paths.socket())).unwrap_or(1))
        }
        "helper" => {
            if !rustix::process::getuid().is_root() {
                eprintln!("the helper runs as root only");
                return ExitCode::FAILURE;
            }
            let config = ncm_agent::helper::Config {
                package: arg(&args, "--package").unwrap_or_else(|| ncm_agent::state::PACKAGE.into()),
                socket: arg(&args, "--socket").map_or_else(|| PathBuf::from("/run/ncm-helper/helper.sock"), PathBuf::from),
            };
            ExitCode::from(u8::try_from(ncm_agent::helper::serve(&config)).unwrap_or(1))
        }
        "retire" => {
            // Asks the root helper to remove its DSM task (package removal).
            match ncm_agent::helper_client::call(&ncm_core::protocol::Request::Retire, std::time::Duration::from_secs(60)) {
                Ok(_) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("retire: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "call" => {
            // Sends one JSON request to the helper and prints the answer (tests, support).
            let Some(text) = args.get(2) else {
                eprintln!("usage: ncmanager call '<json request>'");
                return ExitCode::from(2);
            };
            let request: ncm_core::protocol::Request = match serde_json::from_str(text) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("request: {e}");
                    return ExitCode::from(2);
                }
            };
            match ncm_agent::helper_client::call_raw(&request, std::time::Duration::from_secs(3600)) {
                Ok(r) => {
                    println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                    if r.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "openapi" => {
            println!("{}", serde_json::to_string_pretty(&ncm_agent::openapi::document()).unwrap_or_default());
            ExitCode::SUCCESS
        }
        "task-script" => {
            print!("{}", ncm_agent::task_script::script(args.get(2).map_or("", String::as_str)));
            ExitCode::SUCCESS
        }
        "version" | "--version" => {
            println!("ncmanager {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: ncmanager serve | cgi | helper --package NAME --socket PATH | openapi | task-script SHA256 | version");
            ExitCode::from(2)
        }
    }
}
