//! Fenêtre native de RMoney. Aucun port réseau : l'interface embarquée parle
//! au moteur par un protocole interne à la vue web.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod assets;

use rmoney_app::{App, Files, Store, WORK_FACTOR};
use std::borrow::Cow;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Window, WindowBuilder};
use wry::http::{header, Request, Response};
use wry::{NewWindowResponse, RequestAsyncResponder, WebContext, WebView, WebViewBuilder};

type Failure = Box<dyn std::error::Error>;

const HELP: &str = "rmoney-desktop [--demo] [--data-dir DOSSIER]";

/// Les données ne sortent jamais de la page : aucune origine externe admise.
const CSP: &str = "default-src 'none'; script-src 'self' rmoney:; style-src 'self' rmoney:; \
    img-src 'self' rmoney: data:; connect-src 'self' rmoney:; form-action 'none'; \
    base-uri 'none'; frame-ancestors 'none'";

struct NativeFiles;

/// Vrai pendant une boîte de dialogue : aucune écriture n'est alors en cours,
/// la fenêtre peut se fermer sans attendre.
static CHOOSING: AtomicBool = AtomicBool::new(false);

fn choosing<T>(f: impl FnOnce() -> T) -> T {
    CHOOSING.store(true, Ordering::SeqCst);
    let value = f();
    CHOOSING.store(false, Ordering::SeqCst);
    value
}

impl Files for NativeFiles {
    fn save(&mut self, suggested: &str) -> Option<PathBuf> {
        let extension = suggested.rsplit('.').next().unwrap_or_default();
        choosing(|| {
            rfd::FileDialog::new()
                .set_file_name(suggested)
                .add_filter(extension.to_uppercase(), &[extension])
                .save_file()
        })
    }
    fn open(&mut self) -> Option<PathBuf> {
        choosing(|| {
            rfd::FileDialog::new()
                .add_filter("Sauvegarde RMoney", &["age"])
                .pick_file()
        })
    }
}

enum Job {
    Request(Request<Vec<u8>>, RequestAsyncResponder),
    Quit(Sender<()>),
}

struct Options {
    demo: bool,
    dir: PathBuf,
}

fn options() -> Result<Options, Failure> {
    let (mut demo, mut dir) = (false, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--demo") => demo = true,
            Some("--data-dir") => dir = Some(PathBuf::from(args.next().ok_or(HELP)?)),
            _ => return Err(HELP.into()),
        }
    }
    let dir = match dir {
        Some(d) => d,
        None => default_dir().ok_or("Dossier de données introuvable : utiliser --data-dir.")?,
    };
    Ok(Options { demo, dir })
}

fn default_dir() -> Option<PathBuf> {
    let var = |k| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        var("LOCALAPPDATA").map(|d| d.join("RMoney"))
    } else {
        var("XDG_DATA_HOME")
            .or_else(|| Some(var("HOME")?.join(".local/share")))
            .map(|d| d.join("rmoney"))
    }
}

/// Date UTC, seulement pour dater le jeu fictif du mode démonstration.
fn utc_today() -> Result<String, Failure> {
    let days = std::time::UNIX_EPOCH.elapsed()?.as_secs() / 86_400;
    let epoch = rmoney::date::Date::iso("1970-01-01").ok_or("calendrier")?;
    Ok(epoch.add_days(i32::try_from(days)?).to_string())
}

fn respond(
    status: u16,
    mime: &str,
    body: impl Into<Cow<'static, [u8]>>,
) -> Response<Cow<'static, [u8]>> {
    let mut r = Response::new(body.into());
    *r.status_mut() = wry::http::StatusCode::from_u16(status).unwrap_or_default();
    let h = r.headers_mut();
    if let Ok(v) = mime.parse() {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        header::HeaderValue::from_static(CSP),
    );
    h.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    r
}

fn route(app: &mut App, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path();
    let (ok, body) = match (request.method().as_str(), path) {
        ("POST", "/api") => app.handle(request.body()),
        ("POST", "/import") => {
            let name = request
                .headers()
                .get("x-file-name")
                .and_then(|v| v.to_str().ok())
                .map_or_else(|| "releve.csv".into(), percent_decode);
            app.handle_file(&name, request.body())
        }
        ("GET", _) => {
            return match assets::find(path) {
                Some((mime, bytes)) => respond(200, mime, bytes),
                None => respond(404, "text/plain", &b"introuvable"[..]),
            };
        }
        _ => return respond(405, "text/plain", &b""[..]),
    };
    respond(if ok { 200 } else { 422 }, "application/json", body)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |n: usize| b.get(n).and_then(|c| char::from(*c).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Seul fil à toucher aux données : la fenêtre reste fluide pendant scrypt,
/// un gros import ou une boîte de dialogue.
fn work(mut app: App, jobs: &Receiver<Job>) {
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Request(request, responder) => {
                let response = catch_unwind(AssertUnwindSafe(|| route(&mut app, &request)))
                    .unwrap_or_else(|_| {
                        let body = r#"{"code":"internal","message":"Erreur interne. L’action n’a pas été enregistrée."}"#;
                        respond(500, "application/json", body.as_bytes())
                    });
                responder.respond(response);
            }
            Job::Quit(done) => {
                drop(app);
                let _ = done.send(());
                return;
            }
        }
    }
}

fn view(window: &Window, context: &mut WebContext, jobs: Sender<Job>) -> Result<WebView, Failure> {
    let ours = |url: &str| {
        url.starts_with("rmoney://localhost") || url.starts_with("http://rmoney.localhost/")
    };
    let builder = WebViewBuilder::new_with_web_context(context)
        // Rien n'est conservé par le navigateur : ni cache, ni historique.
        .with_incognito(true)
        .with_general_autofill_enabled(false)
        .with_hotkeys_zoom(true)
        .with_asynchronous_custom_protocol("rmoney".into(), move |_, request, responder| {
            let _ = jobs.send(Job::Request(request, responder));
        })
        .with_navigation_handler(move |url| ours(&url))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_url("rmoney://localhost/");
    #[cfg(windows)]
    let webview = {
        use wry::WebViewBuilderExtWindows;
        builder
            .with_browser_accelerator_keys(cfg!(debug_assertions))
            .with_default_context_menus(cfg!(debug_assertions))
            .build(window)?
    };
    #[cfg(target_os = "macos")]
    let webview = builder.build(window)?;
    #[cfg(not(any(windows, target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().ok_or("fenêtre GTK indisponible")?)?
    };
    Ok(webview)
}

fn start() -> Result<(), Failure> {
    let options = options()?;
    let cache = options.dir.join("webview");
    let app = if options.demo {
        App::demo(Box::new(NativeFiles), &utc_today()?)?
    } else {
        App::new(
            Store::open(options.dir, WORK_FACTOR)?,
            Box::new(NativeFiles),
        )
    };
    let (jobs, inbox) = channel();
    std::thread::Builder::new()
        .name("donnees".into())
        .spawn(move || work(app, &inbox))?;

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title(if options.demo {
            "RMoney · démonstration"
        } else {
            "RMoney"
        })
        .with_inner_size(LogicalSize::new(1240.0, 820.0))
        .with_min_inner_size(LogicalSize::new(420.0, 480.0))
        .build(&event_loop)?;
    // Sans dossier explicite, WebView2 écrit à côté de l'exécutable, ce qui
    // échoue dans un emplacement protégé.
    let mut context = WebContext::new(Some(cache));
    let webview = view(&window, &mut context, jobs.clone())?;

    event_loop.run(move |event, _, flow| {
        let _keep = (&webview, &context);
        *flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            // Laisser finir l'écriture en cours et fermer la base proprement.
            let (done, wait) = channel();
            if !CHOOSING.load(Ordering::SeqCst) && jobs.send(Job::Quit(done)).is_ok() {
                let _ = wait.recv_timeout(Duration::from_secs(5));
            }
            *flow = ControlFlow::Exit;
        }
    })
}

fn main() {
    if let Err(e) = start() {
        eprintln!("{e}");
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("RMoney")
            .set_description(e.to_string())
            .show();
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_de_fichiers_encodes() {
        assert_eq!(percent_decode("relev%C3%A9%20mars.csv"), "relevé mars.csv");
        assert_eq!(percent_decode("100%"), "100%");
    }
}
