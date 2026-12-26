//! Mise à jour depuis les versions publiées sur GitHub.
//!
//! Aucune donnée n'est envoyée : deux téléchargements HTTPS, faits par l'outil
//! du système (curl, sinon wget). Le fichier n'est lancé que si sa somme
//! SHA-256 est celle publiée avec la version.

use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};

const RELEASES: &str = "https://github.com/WinstoneDev/RMoney/releases";
const SUMS: &str = "SHA256SUMS";
/// Version dont l'installation a été lancée. Si elle est encore plus récente
/// que l'application au démarrage suivant, l'installation a échoué.
const ATTEMPT: &str = "essai";

type Result<T> = std::result::Result<T, String>;
type Version = [u32; 3];

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    /// Copie non installée : elle ne sait pas se remplacer.
    Unavailable,
    Current,
    Ready(String),
    Failed(String),
}

impl Status {
    /// La version ne contient que des chiffres et des points : rien à échapper.
    pub fn json(&self) -> String {
        let (state, version) = match self {
            Status::Unavailable => ("unavailable", ""),
            Status::Current => ("current", ""),
            Status::Ready(v) => ("ready", v.as_str()),
            Status::Failed(v) => ("failed", v.as_str()),
        };
        format!(r#"{{"state":"{state}","version":"{version}"}}"#)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Release {
    version: Version,
    name: String,
    sha256: String,
}

struct Ready {
    release: Release,
    file: PathBuf,
}

pub struct Updater {
    /// Dossier d'installation, ou paquet `.app` sous macOS.
    place: Option<PathBuf>,
    /// Dossier de téléchargement, dans le dossier de données.
    dir: PathBuf,
    ready: Mutex<Option<Ready>>,
}

impl Updater {
    pub fn new(data: &Path, enabled: bool) -> Self {
        let exe = std::env::current_exe().ok().filter(|_| enabled);
        Self {
            place: exe.and_then(|e| installation(std::env::consts::OS, &e, Path::exists)),
            dir: data.join("maj"),
            ready: Mutex::new(None),
        }
    }

    fn ready(&self) -> MutexGuard<'_, Option<Ready>> {
        self.ready.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Cherche une version plus récente et la télécharge. Bloquant.
    pub fn check(&self, retry: bool) -> Result<Status> {
        if self.place.is_none() {
            return Ok(Status::Unavailable);
        }
        // Verrou gardé : deux vérifications ne téléchargent pas en même temps.
        let mut ready = self.ready();
        fs::create_dir_all(&self.dir).map_err(text)?;
        let sums = self.dir.join(SUMS);
        fetch(&format!("{RELEASES}/latest/download/{SUMS}"), &sums)?;
        let release = find(&fs::read_to_string(&sums).map_err(text)?, suffix()?)
            .ok_or("La dernière version ne propose pas de fichier pour ce système.")?;
        if release.version <= current() {
            *ready = None;
            let _ = fs::remove_dir_all(&self.dir);
            return Ok(Status::Current);
        }
        let version = show(release.version);
        let attempt = self.dir.join(ATTEMPT);
        if retry {
            let _ = fs::remove_file(&attempt);
        } else if fs::read_to_string(&attempt).is_ok_and(|v| v == version) {
            return Ok(Status::Failed(version));
        }
        let file = self.dir.join(&release.name);
        if verify(&file, &release.sha256).is_err() {
            let part = self.dir.join("partiel");
            let url = format!("{RELEASES}/download/v{version}/{}", release.name);
            fetch(&url, &part)?;
            verify(&part, &release.sha256)?;
            fs::rename(&part, &file).map_err(text)?;
        }
        *ready = Some(Ready { release, file });
        Ok(Status::Ready(version))
    }

    pub fn cancel(&self) {
        *self.ready() = None;
    }

    /// Installe la version prête, s'il y en a une. À appeler données fermées.
    pub fn apply(&self, relaunch: bool) -> Result<()> {
        // Une vérification en cours ne doit pas retenir la fermeture.
        let ready = self.ready.try_lock().ok().and_then(|mut r| r.take());
        let (Some(place), Some(Ready { release, file })) = (&self.place, ready) else {
            return Ok(());
        };
        verify(&file, &release.sha256)?;
        fs::write(self.dir.join(ATTEMPT), show(release.version)).map_err(text)?;
        let done = install(&file, place, &self.dir, relaunch);
        // En cas d'échec, l'ancienne version est intacte : la rouvrir.
        if relaunch && (done.is_err() || !cfg!(windows)) {
            launch(place)?;
        }
        done
    }

    /// Installe depuis un dossier local contenant SHA256SUMS, quelle que soit la
    /// version. Sert au contrôle des installateurs.
    pub fn apply_from(&self, source: &Path) -> Result<()> {
        if self.place.is_none() {
            return Err("Cette copie de RMoney n'a pas été installée.".into());
        }
        let sums = fs::read_to_string(source.join(SUMS)).map_err(text)?;
        let release = find(&sums, suffix()?).ok_or("Aucun fichier pour ce système.")?;
        fs::create_dir_all(&self.dir).map_err(text)?;
        let file = self.dir.join(&release.name);
        fs::copy(source.join(&release.name), &file).map_err(text)?;
        *self.ready() = Some(Ready { release, file });
        self.apply(true)
    }
}

fn text(e: io::Error) -> String {
    e.to_string()
}

fn show(v: Version) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

fn parse(s: &str) -> Option<Version> {
    let mut parts = s.split('.').map(|p| {
        p.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| p.parse().ok())?
    });
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

fn current() -> Version {
    parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}

fn suffix() -> Result<&'static str> {
    suffix_for(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or_else(|| "Aucune version publiée pour ce système.".into())
}

fn suffix_for(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("windows", "x86_64") => "-windows-x64-setup.exe",
        ("windows", "x86") => "-windows-x86-setup.exe",
        ("windows", "aarch64") => "-windows-arm64-setup.exe",
        ("macos", "aarch64") => "-macos-silicon.dmg",
        ("macos", "x86_64") => "-macos-intel.dmg",
        ("linux", "x86_64") => "-linux-x64-setup.run",
        ("linux", "aarch64") => "-linux-arm64-setup.run",
        _ => return None,
    })
}

/// Fichier de ce système dans une liste `sha256sum`. Le nom est reconstruit à
/// partir d'une version numérique : il ne peut pas désigner un autre chemin.
fn find(sums: &str, suffix: &str) -> Option<Release> {
    sums.lines().find_map(|line| {
        let (sha256, name) = line.split_once(' ')?;
        let name = name.trim_start_matches([' ', '*']).trim_end();
        let version = parse(name.strip_prefix("RMoney-")?.strip_suffix(suffix)?)?;
        let valid = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
        valid.then(|| Release {
            version,
            name: format!("RMoney-{}{suffix}", show(version)),
            sha256: sha256.to_ascii_lowercase(),
        })
    })
}

fn verify(file: &Path, expected: &str) -> Result<()> {
    let digest = Sha256::digest(fs::read(file).map_err(text)?);
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    if actual == expected {
        Ok(())
    } else {
        Err("Le fichier téléchargé est altéré. Il n'a pas été installé.".into())
    }
}

fn installation(os: &str, exe: &Path, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let dir = exe.parent()?;
    match os {
        "windows" => exists(&dir.join("unins000.exe")).then(|| dir.into()),
        "macos" => {
            let app = dir.parent()?.parent()?;
            let path = app.to_str()?;
            // Une image disque ou une copie isolée par Gatekeeper est en lecture seule.
            let fixed = path.starts_with("/Volumes/") || path.contains("/AppTranslocation/");
            (path.ends_with(".app") && !fixed).then(|| app.into())
        }
        _ => exists(&dir.join(".rmoney-install")).then(|| dir.into()),
    }
}

/// Commande sans fenêtre de console sous Windows.
fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

fn fetch(url: &str, to: &Path) -> Result<()> {
    #[cfg(windows)]
    let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into()))
        .join("System32\\curl.exe");
    #[cfg(not(windows))]
    let curl = "curl";
    let mut done = command(curl)
        .args(["--fail", "--silent", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--connect-timeout", "15", "--max-time", "900"])
        .args(["--max-filesize", "104857600", "--output"])
        .arg(to)
        .arg(url)
        .status();
    if cfg!(target_os = "linux") && matches!(&done, Err(e) if e.kind() == io::ErrorKind::NotFound) {
        done = command("wget")
            .args(["--quiet", "--https-only", "--timeout=15", "--tries=1", "-O"])
            .arg(to)
            .arg(url)
            .status();
    }
    match done {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err("Mise à jour injoignable. Vérifier la connexion à Internet.".into()),
        Err(_) => Err("Aucun outil de téléchargement (curl) sur ce système.".into()),
    }
}

/// Lance un programme, attend et refuse tout code d'erreur.
#[cfg(not(windows))]
fn run(c: &mut Command) -> Result<()> {
    match c.stdout(std::process::Stdio::null()).status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("L'installation a échoué ({s}).")),
        Err(e) => Err(text(e)),
    }
}

/// L'installateur attend la fin de l'application, puis la relance lui-même.
#[cfg(windows)]
fn install(file: &Path, place: &Path, _: &Path, relaunch: bool) -> Result<()> {
    let mut dir = std::ffi::OsString::from("/DIR=");
    dir.push(place);
    command(file)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/MAJ=1"])
        .arg(if relaunch { "/RELANCE=1" } else { "/RELANCE=0" })
        .arg(dir)
        .spawn()
        .map(drop)
        .map_err(text)
}

#[cfg(target_os = "macos")]
fn install(file: &Path, place: &Path, work: &Path, _: bool) -> Result<()> {
    let parent = place.parent().ok_or("emplacement inattendu")?;
    let (new, old) = (
        parent.join(".RMoney-nouvelle.app"),
        parent.join(".RMoney-ancienne.app"),
    );
    let mount = work.join("image");
    fs::create_dir_all(&mount).map_err(text)?;
    let _ = fs::remove_dir_all(&new);
    let _ = fs::remove_dir_all(&old);
    run(command("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount)
        .arg(file))?;
    let copied = run(command("/usr/bin/ditto")
        .arg(mount.join("RMoney.app"))
        .arg(&new));
    let _ = run(command("/usr/bin/hdiutil")
        .args(["detach", "-force"])
        .arg(&mount));
    let swapped = copied
        .and_then(|()| {
            run(command("/usr/bin/codesign")
                .args(["--verify", "--strict"])
                .arg(&new))
        })
        .and_then(|()| fs::rename(place, &old).map_err(text))
        .and_then(|()| {
            fs::rename(&new, place).map_err(|e| {
                let _ = fs::rename(&old, place);
                text(e)
            })
        });
    let _ = fs::remove_dir_all(&new);
    if swapped.is_ok() {
        let _ = fs::remove_dir_all(&old);
    }
    swapped
}

#[cfg(not(any(windows, target_os = "macos")))]
fn install(file: &Path, place: &Path, _: &Path, _: bool) -> Result<()> {
    run(command("sh")
        .arg(file)
        .args(["--update", "--dir"])
        .arg(place))
}

fn launch(place: &Path) -> Result<()> {
    #[cfg(windows)]
    let mut c = command(place.join("RMoney.exe"));
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = command("/usr/bin/open");
        c.arg("-n").arg(place);
        c
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut c = command(place.join("rmoney"));
    c.spawn().map(drop).map_err(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn choisit_le_fichier_du_systeme() {
        let sums = format!(
            "{}  RMoney-0.10.2-linux-x64-setup.run\n{HASH}  RMoney-0.10.2-macos-intel.dmg\n",
            "0".repeat(64)
        );
        let found = find(&sums, "-macos-intel.dmg").unwrap();
        assert_eq!(found.version, [0, 10, 2]);
        assert_eq!(found.sha256, HASH);
        assert_eq!(found.name, "RMoney-0.10.2-macos-intel.dmg");
        assert_eq!(find(&sums, "-windows-x64-setup.exe"), None);
    }

    #[test]
    fn refuse_un_nom_ou_une_somme_inattendus() {
        for line in [
            format!("{HASH}  RMoney-../../x-macos-intel.dmg"),
            format!("{HASH}  RMoney-1.2-macos-intel.dmg"),
            format!("{HASH}  RMoney-1.2.3.4-macos-intel.dmg"),
            format!("{HASH}  RMoney-1.+2.3-macos-intel.dmg"),
            "abc  RMoney-1.2.3-macos-intel.dmg".into(),
            "<html>".into(),
        ] {
            assert_eq!(find(&line, "-macos-intel.dmg"), None, "{line}");
        }
    }

    #[test]
    fn compare_les_versions_comme_des_nombres() {
        assert!(parse("0.1.10") > parse("0.1.9"));
        assert!(parse("1.0.0") > parse("0.99.99"));
        assert_ne!(current(), [0, 0, 0]);
    }

    #[test]
    fn reconnait_une_copie_installee() {
        let yes = |_: &Path| true;
        let no = |_: &Path| false;
        let exe = Path::new("/opt/rmoney/rmoney");
        assert_eq!(installation("linux", exe, yes), Some("/opt/rmoney".into()));
        assert_eq!(installation("linux", exe, no), None);
        assert_eq!(installation("windows", exe, no), None);
        let mac = |root: &str| {
            let exe = format!("{root}/RMoney.app/Contents/MacOS/RMoney");
            installation("macos", Path::new(&exe), no)
        };
        assert_eq!(
            mac("/Applications"),
            Some("/Applications/RMoney.app".into())
        );
        assert_eq!(mac("/Volumes/RMoney"), None);
        assert_eq!(mac("/private/var/folders/x/AppTranslocation/y/d"), None);
        assert_eq!(
            installation("macos", Path::new("/a/b/target/rmoney"), no),
            None
        );
    }

    #[test]
    fn refuse_un_fichier_altere() {
        let dir = std::env::temp_dir().join(format!("rmoney-maj-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f");
        fs::write(&file, "abc").unwrap();
        assert_eq!(verify(&file, HASH), Ok(()));
        fs::write(&file, "abd").unwrap();
        assert!(verify(&file, HASH).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Demande Internet : `cargo test -p rmoney-desktop -- --ignored`.
    #[test]
    #[ignore = "réseau"]
    fn telecharge_la_derniere_version_publiee() {
        let dir = std::env::temp_dir().join(format!("rmoney-reseau-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (sums, file) = (dir.join(SUMS), dir.join("fichier"));
        fetch(&format!("{RELEASES}/latest/download/{SUMS}"), &sums).unwrap();
        let release = find(&fs::read_to_string(&sums).unwrap(), suffix().unwrap()).unwrap();
        let version = show(release.version);
        fetch(
            &format!("{RELEASES}/download/v{version}/{}", release.name),
            &file,
        )
        .unwrap();
        assert_eq!(verify(&file, &release.sha256), Ok(()));
        assert!(fetch(&format!("{RELEASES}/download/v0.0.0/absent"), &file).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
