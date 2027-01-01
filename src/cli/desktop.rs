//! What the command line does with the computer it is installed on: open the app, install updates.

use super::Host;
use crate::core::error::{err, Error, Result};

const LAB: &str = "kotan-tech/physiqz-lab";
const ENGINE: &str = "bayramkotan/physiqz";

/// How this program came onto the computer.
#[derive(Debug, PartialEq)]
enum Origin {
    Npm,
    Pipx,
    Uv,
    /// With the Python that runs it.
    Pip(String),
    Cargo,
    /// An archive from the release page, unpacked into this folder.
    Archive(String),
}

fn origin(host: &dyn Host) -> Origin {
    let program = host.program();
    if program == "npm" {
        return Origin::Npm;
    }
    // Set by the Python package: the engine then runs inside that Python.
    if let Some(python) = host.variable("PHYSIQZ_PYTHON") {
        let path = python.replace('\\', "/");
        return if path.contains("/pipx/") {
            Origin::Pipx
        } else if path.contains("/uv/tools/") {
            Origin::Uv
        } else {
            Origin::Pip(python)
        };
    }
    let path = program.replace('\\', "/");
    if path.contains("/.cargo/") || host.variable("CARGO_HOME").is_some_and(|c| path.contains(&c.replace('\\', "/"))) {
        return Origin::Cargo;
    }
    Origin::Archive(path.rsplit_once('/').map_or(".".into(), |p| p.0.into()))
}

fn lab_program(host: &dyn Host) -> Option<String> {
    let path = match host.system().as_str() {
        "linux" => format!("{}/.local/opt/physiqz-lab/physiqz_lab", host.variable("HOME")?),
        "windows" => format!("{}\\Programs\\Physiqz Lab\\physiqz_lab.exe", host.variable("LOCALAPPDATA")?),
        _ => return None,
    };
    Some(path)
}

pub fn lab(host: &dyn Host, file: Option<&str>, install: bool) -> Result<String> {
    let Some(program) = lab_program(host) else {
        return err("Physiqz Lab runs on Linux, Windows and Android");
    };
    if let Some(f) = file {
        if !host.is_file(f) {
            return err(format!("there is no file {f}"));
        }
    }
    let mut text = String::new();
    if install || !host.is_file(&program) {
        if !install {
            host.print("Physiqz Lab is not installed yet; installing it now.\n");
        }
        install_lab(host)?;
        text += "Physiqz Lab is installed.\n";
        if install && file.is_none() {
            return Ok(text);
        }
    }
    let arguments: Vec<&str> = file.into_iter().collect();
    host.start(&program, &arguments, false).map_err(|e| Error(format!("cannot start {program}: {e}")))?;
    Ok(text + "Physiqz Lab is open.\n")
}

fn install_lab(host: &dyn Host) -> Result<()> {
    let why = format!(
        "Physiqz Lab could not be installed. Its releases ({LAB}) are not public: \
         the GitHub program 'gh' must be installed and signed in ('gh auth login') with access to them"
    );
    let done = if host.system() == "windows" {
        let script = format!(
            "$ErrorActionPreference='Stop'; $d=Join-Path $env:TEMP 'physiqz-lab-install'; \
             if (Test-Path $d) {{ Remove-Item -Recurse -Force $d }}; \
             gh release download -R {LAB} -p '*windows*' -D $d; if ($LASTEXITCODE -ne 0) {{ exit 1 }}; \
             Expand-Archive (Get-Item \"$d\\*.zip\") $d -Force; \
             & powershell -NoProfile -ExecutionPolicy Bypass -File \"$d\\physiqz-lab\\install.ps1\"; \
             $code=$LASTEXITCODE; Remove-Item -Recurse -Force $d; exit $code"
        );
        host.start("powershell", &["-NoProfile", "-Command", &script], true)
    } else {
        let script = format!(
            "set -e; d=$(mktemp -d); trap 'rm -rf \"$d\"' EXIT; \
             gh release download -R {LAB} -p '*linux*' -D \"$d\"; \
             tar -xzf \"$d\"/*.tar.gz -C \"$d\"; sh \"$d/physiqz-lab/install.sh\""
        );
        host.start("sh", &["-c", &script], true)
    };
    if done == Ok(0) { Ok(()) } else { err(why) }
}

pub fn update(host: &dyn Host) -> Result<String> {
    let windows = host.system() == "windows";
    let origin = origin(host);
    let command: Vec<&str> = match &origin {
        Origin::Npm => vec!["npm", "install", "-g", "physiqz@latest"],
        Origin::Pipx => vec!["pipx", "upgrade", "--pip-args=--no-cache-dir", "physiqz"],
        Origin::Uv => vec!["uv", "tool", "upgrade", "--no-cache", "physiqz"],
        Origin::Pip(python) => vec![python, "-m", "pip", "install", "--upgrade", "--no-cache-dir", "physiqz"],
        Origin::Cargo => vec!["cargo", "install", "--locked", "physiqz"],
        Origin::Archive(_) => vec![],
    };
    let script = match &origin {
        Origin::Archive(folder) => Some(unpack(host, folder)?),
        _ => None,
    };
    let lab = lab_program(host).is_some_and(|p| host.is_file(&p));
    if windows && origin != Origin::Npm {
        // Windows does not replace a program that runs, so the work goes on in a new window.
        let first = script.unwrap_or_else(|| {
            let words: Vec<String> = command.iter().map(|w| format!("'{}'", w.replace('\'', "''"))).collect();
            format!("& {}", words.join(" "))
        });
        let then = if lab { "; pqz lab --install" } else { "" };
        let all = format!("Start-Sleep 2; {first}; pqz --version{then}");
        host.start("powershell", &["-NoProfile", "-NoExit", "-Command", &all], false)
            .map_err(|e| Error(format!("cannot start the update: {e}")))?;
        return Ok("The update goes on in a new window.\n".into());
    }
    let code = match &script {
        Some(s) => host.start("sh", &["-c", s], true),
        None => host.start(command[0], &command[1..], true),
    };
    match code {
        Ok(0) => {}
        Ok(_) => return err("the update failed; the lines above say why"),
        Err(e) => return err(format!("cannot run {}: {e}", command.first().unwrap_or(&"sh"))),
    }
    let mut text = "physiqz is up to date; 'pqz --version' shows the version.\n".to_string();
    if lab {
        match install_lab(host) {
            Ok(()) => text += "Physiqz Lab is up to date.\n",
            Err(e) => text = format!("{text}{e}\n"),
        }
    }
    Ok(text)
}

/// A script that puts the newest archive from the release page over `folder`.
fn unpack(host: &dyn Host, folder: &str) -> Result<String> {
    let machine = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" };
    let system = host.system();
    if folder.contains('\'') {
        return err(format!("the folder {folder} has a quotation mark in its name; update it by hand"));
    }
    Ok(match system.as_str() {
        "windows" => format!(
            "$ErrorActionPreference='Stop'; $v=(Invoke-RestMethod https://api.github.com/repos/{ENGINE}/releases/latest).tag_name; \
             $z=Join-Path $env:TEMP 'physiqz.zip'; \
             Invoke-WebRequest \"https://github.com/{ENGINE}/releases/download/$v/physiqz-$v-windows-x86_64.zip\" -OutFile $z; \
             Expand-Archive $z '{folder}' -Force; Remove-Item $z"
        ),
        "linux" | "macos" => format!(
            "set -e; v=$(curl -fsSLo /dev/null -w '%{{url_effective}}' https://github.com/{ENGINE}/releases/latest); v=${{v##*/}}; \
             curl -fsSL \"https://github.com/{ENGINE}/releases/download/$v/physiqz-$v-{system}-{machine}.tar.gz\" | tar -xzf - -C '{folder}'"
        ),
        _ => return err(format!("there is no ready-made program for {system}; use 'cargo install --locked physiqz'")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        system: &'static str,
        program: &'static str,
        python: Option<&'static str>,
        lab: bool,
        calls: RefCell<Vec<String>>,
    }

    impl Host for Fake {
        fn read(&self, _: &str) -> std::result::Result<String, String> {
            Err("no".into())
        }
        fn write(&self, _: &str, _: &str) -> std::result::Result<(), String> {
            Ok(())
        }
        fn is_file(&self, path: &str) -> bool {
            self.lab && path.contains("physiqz_lab")
        }
        fn print(&self, _: &str) {}
        fn print_error(&self, _: &str) {}
        fn system(&self) -> String {
            self.system.into()
        }
        fn variable(&self, name: &str) -> Option<String> {
            match name {
                "PHYSIQZ_PYTHON" => self.python.map(String::from),
                "HOME" | "LOCALAPPDATA" => Some("home".into()),
                _ => None,
            }
        }
        fn program(&self) -> String {
            self.program.into()
        }
        fn start(&self, program: &str, arguments: &[&str], wait: bool) -> std::result::Result<i32, String> {
            self.calls.borrow_mut().push(format!("{wait} {program} {}", arguments.join(" ")));
            Ok(0)
        }
    }

    fn calls(system: &'static str, program: &'static str, python: Option<&'static str>, lab: bool) -> Vec<String> {
        let f = Fake { system, program, python, lab, calls: RefCell::default() };
        update(&f).unwrap();
        f.calls.into_inner()
    }

    #[test]
    fn updates_follow_the_installation() {
        let first = |p, y| calls("linux", p, y, false).remove(0);
        assert_eq!(first("npm", None), "true npm install -g physiqz@latest");
        assert!(first("/usr/bin/python3", Some("/h/.local/share/pipx/venvs/physiqz/bin/python")).starts_with("true pipx upgrade"));
        assert!(first("/usr/bin/python3", Some("/h/.local/share/uv/tools/physiqz/bin/python")).starts_with("true uv tool upgrade"));
        assert!(first("/usr/bin/python3", Some("/v/bin/python")).starts_with("true /v/bin/python -m pip install"));
        assert!(first("/h/.cargo/bin/pqz", None).starts_with("true cargo install"));
        assert!(first("/opt/pqz/pqz", None).contains("-C '/opt/pqz'"));
        assert_eq!(calls("linux", "npm", None, true).len(), 2);
        let w = calls("windows", "C:\\py\\python.exe", Some("C:\\py\\python.exe"), true);
        assert!(w[0].starts_with("false powershell") && w[0].contains("& 'C:\\py\\python.exe' '-m' 'pip'") && w[0].ends_with("pqz lab --install"), "{w:?}");
    }

    #[test]
    fn lab_opens_and_installs() {
        let f = Fake { system: "linux", program: "npm", python: None, lab: true, calls: RefCell::default() };
        lab(&f, None, false).unwrap();
        assert_eq!(f.calls.borrow()[0], "false home/.local/opt/physiqz-lab/physiqz_lab ");
        assert!(lab(&f, Some("none.toml"), false).is_err());
        let f = Fake { lab: false, ..f };
        lab(&f, None, false).unwrap();
        assert!(f.calls.borrow()[1].contains("gh release download"));
        assert!(lab(&Fake { system: "macos", ..f }, None, false).is_err());
    }
}
