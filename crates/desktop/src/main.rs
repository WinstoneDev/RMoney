//! Fenêtre native de RMoney. Aucun port réseau : l'interface embarquée parle
//! au moteur par un protocole interne à la vue web. Seul `update` télécharge.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod assets;
mod update;

use rmoney_app::{App, Files, Store, WORK_FACTOR};
use std::borrow::Cow;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use update::Updater;
use wry::http::{header, Request, Response};
use wry::{NewWindowResponse, RequestAsyncResponder, WebContext, WebView, WebViewBuilder};

type Failure = Box<dyn std::error::Error>;

const HELP: &str = "rmoney-desktop [--demo] [--check] [--update DOSSIER] [--data-dir DOSSIER]";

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

/// Demandes adressées à la fenêtre.
#[derive(Debug, Clone, Copy)]
enum Signal {
    /// Résultat de l'autocontrôle.
    Checked(bool),
    /// Installer la mise à jour prête, puis rouvrir.
    Restart,
}

struct Options {
    demo: bool,
    /// Autocontrôle sur données fictives, puis sortie avec un code.
    check: bool,
    /// Installe depuis un dossier local, puis rouvre l'application.
    update: Option<PathBuf>,
    dir: PathBuf,
}

fn options() -> Result<Options, Failure> {
    let (mut demo, mut check, mut update, mut dir) = (false, false, None, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--demo") => demo = true,
            Some("--check") => (demo, check) = (true, true),
            Some("--update") => update = Some(PathBuf::from(args.next().ok_or(HELP)?)),
            Some("--data-dir") => dir = Some(PathBuf::from(args.next().ok_or(HELP)?)),
            _ => return Err(HELP.into()),
        }
    }
    let dir = match dir {
        Some(d) => d,
        None => default_dir().ok_or("Dossier de données introuvable : utiliser --data-dir.")?,
    };
    Ok(Options {
        demo,
        check,
        update,
        dir,
    })
}

fn default_dir() -> Option<PathBuf> {
    data_dir(std::env::consts::OS, |k| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    })
}

fn data_dir(os: &str, var: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    match os {
        "windows" => var("LOCALAPPDATA").map(|d| d.join("RMoney")),
        "macos" => var("HOME").map(|d| d.join("Library/Application Support/RMoney")),
        _ => var("XDG_DATA_HOME")
            .or_else(|| Some(var("HOME")?.join(".local/share")))
            .map(|d| d.join("rmoney")),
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

/// Mises à jour, hors du fil des données : un téléchargement ne bloque rien.
fn update_route(
    path: &str,
    updater: &Updater,
    window: &EventLoopProxy<Signal>,
) -> Response<Cow<'static, [u8]>> {
    let retry = match path {
        "/update/check" => false,
        "/update/retry" => true,
        "/update/cancel" => {
            updater.cancel();
            return respond(200, "application/json", &b"null"[..]);
        }
        "/update/restart" => {
            let _ = window.send_event(Signal::Restart);
            return respond(200, "application/json", &b"null"[..]);
        }
        _ => return respond(404, "text/plain", &b"introuvable"[..]),
    };
    match updater.check(retry) {
        Ok(status) => respond(200, "application/json", status.json().into_bytes()),
        Err(message) => {
            eprintln!("mise à jour : {message}");
            let body = serde_json::json!({ "code": "update", "message": message });
            respond(422, "application/json", body.to_string().into_bytes())
        }
    }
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

fn view(
    window: &Window,
    context: &mut WebContext,
    jobs: Sender<Job>,
    updater: Arc<Updater>,
    signals: EventLoopProxy<Signal>,
    check: bool,
) -> Result<WebView, Failure> {
    let ours = |url: &str| {
        url.starts_with("rmoney://localhost") || url.starts_with("http://rmoney.localhost/")
    };
    let url = if check {
        "rmoney://localhost/?check"
    } else {
        "rmoney://localhost/"
    };
    let builder = WebViewBuilder::new_with_web_context(context)
        // Rien n'est conservé par le navigateur : ni cache, ni historique.
        .with_incognito(true)
        .with_general_autofill_enabled(false)
        .with_hotkeys_zoom(true)
        .with_asynchronous_custom_protocol("rmoney".into(), move |_, request, responder| {
            let path = request.uri().path();
            if check && path == "/check" {
                eprintln!("{}", String::from_utf8_lossy(request.body()));
                let _ = signals.send_event(Signal::Checked(request.body() == b"ok"));
                return responder.respond(respond(200, "text/plain", &b""[..]));
            }
            if request.method() == "POST" && path.starts_with("/update/") {
                let (path, updater, signals) = (path.to_owned(), updater.clone(), signals.clone());
                std::thread::spawn(move || {
                    responder.respond(update_route(&path, &updater, &signals));
                });
                return;
            }
            let _ = jobs.send(Job::Request(request, responder));
        })
        .with_navigation_handler(move |url| ours(&url))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_url(url);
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

/// Menu de l'application : c'est lui qui porte ⌘C, ⌘V et ⌘Q sous macOS.
#[cfg(target_os = "macos")]
fn menu() -> Result<muda::Menu, Failure> {
    use muda::{Menu, PredefinedMenuItem as Item, Submenu};
    let app = Submenu::with_items(
        "RMoney",
        true,
        &[
            &Item::hide(Some("Masquer RMoney")),
            &Item::hide_others(Some("Masquer les autres")),
            &Item::show_all(Some("Tout afficher")),
            &Item::separator(),
            &Item::quit(Some("Quitter RMoney")),
        ],
    )?;
    let edit = Submenu::with_items(
        "Édition",
        true,
        &[
            &Item::undo(Some("Annuler")),
            &Item::redo(Some("Rétablir")),
            &Item::separator(),
            &Item::cut(Some("Couper")),
            &Item::copy(Some("Copier")),
            &Item::paste(Some("Coller")),
            &Item::select_all(Some("Tout sélectionner")),
        ],
    )?;
    let window = Submenu::with_items(
        "Fenêtre",
        true,
        &[
            &Item::minimize(Some("Réduire")),
            &Item::fullscreen(Some("Plein écran")),
        ],
    )?;
    let menu = Menu::with_items(&[&app, &edit, &window])?;
    menu.init_for_nsapp();
    Ok(menu)
}

/// Ferme les données, puis installe la mise à jour prête s'il y en a une.
fn close(window: &Window, jobs: &Sender<Job>, updater: &Updater, relaunch: bool) {
    window.set_visible(false);
    finish(jobs);
    if let Err(e) = updater.apply(relaunch) {
        eprintln!("mise à jour : {e}");
    }
}

/// Laisse finir l'écriture en cours et ferme la base proprement.
fn finish(jobs: &Sender<Job>) {
    let (done, wait) = channel();
    if !CHOOSING.load(Ordering::SeqCst) && jobs.send(Job::Quit(done)).is_ok() {
        let _ = wait.recv_timeout(Duration::from_secs(5));
    }
}

fn start() -> Result<(), Failure> {
    let options = options()?;
    let updater = Arc::new(Updater::new(&options.dir, !options.demo));
    if let Some(source) = options.update {
        // Sans fenêtre : le résultat est dans le code de sortie.
        if let Err(e) = updater.apply_from(&source) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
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

    let event_loop = EventLoopBuilder::<Signal>::with_user_event().build();
    if options.check {
        let late = event_loop.create_proxy();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(90));
            eprintln!("échec : délai dépassé");
            let _ = late.send_event(Signal::Checked(false));
        });
    }
    #[cfg(target_os = "macos")]
    let _menu = menu()?;
    let window = WindowBuilder::new()
        .with_title(if options.demo {
            "RMoney · démonstration"
        } else {
            "RMoney"
        })
        .with_inner_size(LogicalSize::new(1240.0, 820.0))
        .with_min_inner_size(LogicalSize::new(420.0, 480.0))
        .build(&event_loop)?;
    #[cfg(windows)]
    {
        use tao::platform::windows::IconExtWindows;
        // Icône n° 1 de l'exécutable, posée par build.rs.
        window.set_window_icon(tao::window::Icon::from_resource(1, None).ok());
    }
    // Sans dossier explicite, WebView2 écrit à côté de l'exécutable, ce qui
    // échoue dans un emplacement protégé.
    let mut context = WebContext::new(Some(cache));
    let webview = view(
        &window,
        &mut context,
        jobs.clone(),
        updater.clone(),
        event_loop.create_proxy(),
        options.check,
    )?;

    event_loop.run(move |event, _, flow| {
        let _keep = (&webview, &context);
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                close(&window, &jobs, &updater, false);
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(Signal::Restart) => {
                close(&window, &jobs, &updater, true);
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(Signal::Checked(ok)) => {
                finish(&jobs);
                *flow = ControlFlow::ExitWithCode(i32::from(!ok));
            }
            // ⌘Q sous macOS ne passe pas par la fermeture de la fenêtre.
            Event::LoopDestroyed => close(&window, &jobs, &updater, false),
            _ => {}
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
    fn dossier_de_donnees_selon_le_systeme() {
        let dir = |os| data_dir(os, |k| (k != "XDG_DATA_HOME").then(|| PathBuf::from(k)));
        let at = |parts: &[&str]| Some(parts.iter().collect::<PathBuf>());
        assert_eq!(dir("windows"), at(&["LOCALAPPDATA", "RMoney"]));
        assert_eq!(
            dir("macos"),
            at(&["HOME", "Library", "Application Support", "RMoney"])
        );
        assert_eq!(dir("linux"), at(&["HOME", ".local", "share", "rmoney"]));
    }

    #[test]
    fn noms_de_fichiers_encodes() {
        assert_eq!(percent_decode("relev%C3%A9%20mars.csv"), "relevé mars.csv");
        assert_eq!(percent_decode("100%"), "100%");
    }
}
