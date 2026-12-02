#![windows_subsystem = "windows"]

use clap::Parser;
use include_dir::{include_dir, Dir};
use serde_json::{json, Value};
use std::path::PathBuf;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use tm_updater::bridge::{Backend, FolderKind, UserEvent, INIT_SCRIPT};
use wry::{http::Response, WebContext, WebViewBuilder};

static FRONTEND_DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../src/updater/gui/frontend/dist");

#[derive(Parser, Debug)]
#[command(name = "updater_gui", about = "Test Matrix Updater GUI")]
struct Args {
    #[arg(long)]
    dev: bool,
    #[arg(long)]
    project: Option<String>,
}

fn app_local_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Test Matrix").join("Updater")
}

fn report_fatal(title: &str, detail: &str) {
    let log_dir = app_local_dir();
    let _ = std::fs::create_dir_all(&log_dir);
    let _ = std::fs::write(log_dir.join("updater_gui_crash.log"), format!("{title}\n{detail}\n"));

    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(detail)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

fn mime_for(path: &str) -> &'static str {
    if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".js") || path.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".json") {
        "application/json"
    } else {
        "application/octet-stream"
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        report_fatal("Test Matrix Updater 發生錯誤", &info.to_string());
    }));

    let args = Args::parse();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let backend = Backend::new(exe_dir, args.project.as_deref(), proxy);

    let window = match WindowBuilder::new()
        .with_title("Test Matrix Updater")
        .with_inner_size(LogicalSize::new(1200.0, 720.0))
        .with_min_inner_size(LogicalSize::new(900.0, 420.0))
        .build(&event_loop)
    {
        Ok(w) => w,
        Err(e) => {
            report_fatal("無法建立視窗", &format!("WindowBuilder 失敗：{e}"));
            return;
        }
    };

    // Keep WebView2 user data in %LOCALAPPDATA% so running from read-only
    // directories or network shares never fails with Access Denied.
    let webview_data_dir = app_local_dir().join("WebView2");
    let _ = std::fs::create_dir_all(&webview_data_dir);
    let mut web_context = WebContext::new(Some(webview_data_dir));

    let ipc_backend = std::sync::Arc::clone(&backend);
    let builder = WebViewBuilder::with_web_context(&mut web_context)
        .with_initialization_script(INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            ipc_backend.handle_ipc(req.body());
        })
        .with_custom_protocol("tm".into(), |_id, request| {
            let rel = request.uri().path().trim_start_matches('/');
            let rel = if rel.is_empty() { "index.html" } else { rel };
            if let Some(file) = FRONTEND_DIST.get_file(rel) {
                Response::builder()
                    .header("Content-Type", mime_for(rel))
                    .body(file.contents().to_vec().into())
                    .unwrap()
            } else {
                Response::builder()
                    .status(404)
                    .body(Vec::new().into())
                    .unwrap()
            }
        });

    let url = if args.dev {
        "http://localhost:15173"
    } else {
        "tm://localhost/index.html"
    };

    let webview = match builder.with_url(url).build(&window) {
        Ok(wv) => wv,
        Err(e) => {
            report_fatal(
                "無法啟動 WebView2 介面",
                &format!(
                    "請確認此電腦已安裝 Microsoft Edge WebView2 Runtime。\n\n詳細錯誤：{e}"
                ),
            );
            return;
        }
    };

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::EvalJs(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::PickFolder { id, kind }) => {
                let start_dir = backend.default_folder_for(kind);
                let mut dialog = rfd::FileDialog::new().set_parent(&window);
                if !start_dir.is_empty() && std::path::Path::new(&start_dir).is_dir() {
                    dialog = dialog.set_directory(&start_dir);
                }
                let picked = dialog.pick_folder();
                let res: Value = match picked {
                    None => json!({
                        "cancelled": true,
                        "reason": Value::Null,
                        "target": backend.get_target(),
                    }),
                    Some(path) => {
                        let path_str = path.display().to_string();
                        match kind {
                            FolderKind::Target => backend.set_target(&path_str),
                            FolderKind::Source => backend.set_source(&path_str),
                        }
                    }
                };
                let _ = webview.evaluate_script(&format!("window.__tmResolve({id}, {res})"));
            }
            _ => {}
        }
    });
}
