//! Interface embarquée dans l'exécutable.

macro_rules! assets {
    ($($path:literal),* $(,)?) => {
        &[$((concat!("/", $path), include_bytes!(concat!("../ui/", $path)))),*]
    };
}

static FILES: &[(&str, &[u8])] = assets![
    "index.html",
    "style.css",
    "js/main.js",
    "js/check.js",
    "js/core.js",
    "js/format.js",
    "js/update.js",
    "js/charts.js",
    "js/pages/overview.js",
    "js/pages/operations.js",
    "js/pages/importing.js",
    "js/pages/budget.js",
    "js/pages/planning.js",
    "js/pages/scenarios.js",
    "js/pages/accounts.js",
    "js/pages/privacy.js",
];

pub fn find(path: &str) -> Option<(&'static str, &'static [u8])> {
    let path = if path == "/" { "/index.html" } else { path };
    let (name, bytes) = FILES.iter().find(|f| f.0 == path)?;
    let mime = match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        _ => "application/octet-stream",
    };
    Some((mime, bytes))
}
