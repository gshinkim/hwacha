#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{
    webview::{DownloadEvent, NewWindowResponse, PageLoadEvent},
    Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

const UI_URL: &str = "http://127.0.0.1:47138/hwacha/";
const FLUSH_DONE: &str = "/hwacha/__desktop_flush_done__";

#[derive(Default)]
struct Engine {
    child: Mutex<Option<Child>>,
    closing: AtomicBool,
}

impl Engine {
    fn stop(&self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn port_open(port: u16) -> bool {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_ok()
}

fn is_app_url(url: &Url) -> bool {
    url.scheme() == "http" && url.host_str() == Some("127.0.0.1") && url.port() == Some(47138)
}

fn is_web_url(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

fn is_windows_loading_url(url: &Url) -> bool {
    cfg!(windows)
        && url.scheme() == "http"
        && url.host_str() == Some("tauri.localhost")
        && url.port().is_none()
}

fn tail(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(file.metadata()?.len().saturating_sub(6000)))?;
    let mut bytes = Vec::new();
    file.take(6000).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn start_engine(resources: &Path, log: &Path) -> io::Result<Child> {
    let executable = if cfg!(windows) {
        "python.exe"
    } else {
        "bin/python3"
    };
    let mut command = Command::new(resources.join("python").join(executable));
    fs::create_dir_all(log.parent().expect("log has a parent directory"))?;
    let file = File::create(log)?;
    command
        .args(["-EsBu", "-X", "utf8"])
        .arg(resources.join("server/launcher.py"))
        .arg("--dist")
        .arg(resources.join("dist"))
        .arg("--watch-parent")
        .env("HWACHA_PORT", "47137")
        .stdin(Stdio::null())
        .stdout(Stdio::from(file.try_clone()?))
        .stderr(Stdio::from(file));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

fn wait_for_engine(window: WebviewWindow, engine: Arc<Engine>, resources: PathBuf, log: PathBuf) {
    let start = || -> Result<(), Box<dyn std::error::Error>> {
        if !(port_open(47137) && port_open(47138)) {
            let mut child = engine.child.lock().unwrap();
            if engine.closing.load(Ordering::Acquire) {
                return Ok(());
            }
            *child = Some(start_engine(&resources, &log)?);
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        while !engine.closing.load(Ordering::Acquire) {
            if let Some(child) = engine.child.lock().unwrap().as_mut() {
                if let Some(status) = child.try_wait()? {
                    return Err(format!("The Nitro engine exited with {status}.").into());
                }
            }
            if port_open(47137) && port_open(47138) {
                window.navigate(UI_URL.parse()?)?;
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("The Nitro engine did not start within 60 seconds.".into());
            }
            thread::sleep(Duration::from_millis(150));
        }
        Ok(())
    };
    if let Err(error) = start() {
        engine.stop();
        let details = format!(
            "{error}\n\nLog: {}\n{}",
            log.display(),
            tail(&log).unwrap_or_default()
        );
        let details = serde_json::to_string(&details).expect("serializing a string");
        let _ = window.eval(format!(
            "document.getElementById('status').textContent = 'Could not start Hwacha';\
             document.getElementById('details').textContent = {details};"
        ));
    }
}

fn download_path(folder: &Path, default: &Path) -> Option<PathBuf> {
    let mut path = folder.join(default.file_name()?);
    if path.exists() {
        let stem = default.file_stem()?.to_string_lossy();
        let extension = default
            .extension()
            .map(|ext| format!(".{}", ext.to_string_lossy()))
            .unwrap_or_default();
        let mut count = 1;
        while path.exists() {
            path = folder.join(format!("{stem} {count}{extension}"));
            count += 1;
        }
    }
    Some(path)
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let engine = Arc::new(Engine::default());
            let startup = AtomicBool::new(false);
            let resources = app.path().resource_dir()?;
            let log = app.path().local_data_dir()?.join("Hwacha/IridiumNitro.log");
            let downloads = app
                .path()
                .download_dir()
                .or_else(|_| app.path().home_dir().map(|home| home.join("Downloads")))
                .ok();
            let (flushed, flush_result) = mpsc::sync_channel(1);
            let flush_result = Mutex::new(Some(flush_result));
            let navigation_engine = Arc::clone(&engine);
            let startup_engine = Arc::clone(&engine);
            let builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()));
            let window = builder
                .title("Hwacha")
                .inner_size(1400., 900.)
                .disable_drag_drop_handler()
                .enable_clipboard_access()
                .on_page_load(move |window, event| {
                    if matches!(event.event(), PageLoadEvent::Finished)
                        && !startup.swap(true, Ordering::AcqRel)
                    {
                        let engine = Arc::clone(&startup_engine);
                        let resources = resources.clone();
                        let log = log.clone();
                        thread::spawn(move || wait_for_engine(window, engine, resources, log));
                    }
                })
                .on_navigation(move |url| {
                    if is_app_url(url) && url.path() == FLUSH_DONE {
                        if navigation_engine.closing.load(Ordering::Acquire) {
                            let _ = flushed.try_send(());
                        }
                        return false;
                    }
                    if is_web_url(url) && !is_app_url(url) && !is_windows_loading_url(url) {
                        let _ = open::that_detached(url.as_str());
                        return false;
                    }
                    true
                })
                .on_new_window(|url, _| {
                    if is_web_url(&url) {
                        let _ = open::that_detached(url.as_str());
                    }
                    NewWindowResponse::Deny
                })
                .on_download(move |_, event| {
                    if let DownloadEvent::Requested { destination, .. } = event {
                        if let Some(folder) = &downloads {
                            if fs::create_dir_all(folder).is_ok() {
                                if let Some(path) = download_path(folder, destination) {
                                    *destination = path;
                                }
                            }
                        }
                    }
                    true
                })
                .build()?;
            let closing_window = window.clone();
            window.on_window_event(move |event| {
                let WindowEvent::CloseRequested { api, .. } = event else {
                    return;
                };
                api.prevent_close();
                if engine.closing.swap(true, Ordering::AcqRel) {
                    return;
                }
                let window = closing_window.clone();
                let app = window.app_handle().clone();
                let engine = Arc::clone(&engine);
                let flush_result = flush_result
                    .lock()
                    .unwrap()
                    .take()
                    .expect("first close request");
                thread::spawn(move || {
                    if window.url().is_ok_and(|url| is_app_url(&url)) {
                        // The navigation callback acknowledges completion without granting the page native IPC.
                        let script = format!(
                            "(async () => {{ try {{ await window.hwachaFlush?.(); }} \
                             finally {{ window.location.assign('{FLUSH_DONE}'); }} }})()"
                        );
                        if window.eval(script).is_ok() {
                            let _ = flush_result.recv_timeout(Duration::from_secs(2));
                        }
                    }
                    engine.stop();
                    app.exit(0);
                });
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("could not run Hwacha");
}
