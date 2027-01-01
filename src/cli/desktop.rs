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

/// Shortcuts in the menu and on the desktop: to Physiqz Lab if it is installed, otherwise to a
/// terminal in which physiqz is ready. The same for every way of installing it.
pub fn shortcut(host: &dyn Host, remove: bool) -> Result<String> {
    let lab = lab_program(host).filter(|p| host.is_file(p));
    let system = host.system();
    if let (Some(program), false) = (&lab, remove) {
        // The app brings its own script; an app from before that gets it with its newest version.
        let windows = system == "windows";
        let folder = program.rsplit_once(if windows { '\\' } else { '/' }).map_or("", |p| p.0);
        let script = if windows { format!("{folder}\\shortcut.ps1") } else { format!("{folder}/shortcut.sh") };
        let done = match (host.is_file(&script), windows) {
            (false, _) => install_lab(host).map(|()| 0).map_err(|e| e.0),
            (true, true) => host.start("powershell", &["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &script], true),
            (true, false) => host.start("sh", &[&script], true),
        };
        return match done {
            Ok(0) => Ok("Shortcuts to Physiqz Lab are in the menu and on the desktop.\n".into()),
            Ok(_) => err("the shortcuts could not be made; the lines above say why"),
            Err(e) => err(e),
        };
    }
    let done = match system.as_str() {
        "linux" => host.start("sh", &["-c", &linux_shortcut(host, remove)], true),
        "macos" => host.start("sh", &["-c", &macos_shortcut(host, remove)], true),
        "windows" => host.start("powershell", &["-NoProfile", "-Command", &windows_shortcut(host, remove)], true),
        other => return err(format!("physiqz cannot make shortcuts on {other}")),
    };
    match done {
        Ok(0) if remove => Ok("The shortcuts are removed.\n".into()),
        Ok(0) if system == "macos" => Ok("A shortcut to physiqz is on the desktop.\n".into()),
        Ok(0) => Ok("Shortcuts to physiqz are in the menu and on the desktop.\n".into()),
        Ok(_) => err("the shortcuts could not be made; the lines above say why"),
        Err(e) => err(format!("the shortcuts could not be made: {e}")),
    }
}

fn sh_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Lines of a script that open a shell in which `pqz` is found, whatever the PATH of the desktop is.
fn sh_open(host: &dyn Host) -> String {
    // `$found` is filled in while the shortcut is made, when the PATH of the user is there.
    let (found, call) = match origin(host) {
        Origin::Pip(python) => (format!("found=$(dirname {})", sh_quoted(&python)), format!("{} -m physiqz", sh_quoted(&python))),
        Origin::Cargo | Origin::Archive(_) => {
            let program = host.program();
            (format!("found=$(dirname {})", sh_quoted(&program)), sh_quoted(&program))
        }
        Origin::Npm | Origin::Pipx | Origin::Uv => {
            ("found=$(dirname \"$(command -v pqz || command -v physiqz)\")".into(), "pqz".into())
        }
    };
    format!(
        "{found}; open() {{ printf '%s\\n' '#!/bin/sh' \"PATH=\\\"$found\\\":\\$PATH\" 'export PATH' 'cd' {} 'exec \"${{SHELL:-sh}}\"'; }}",
        sh_quoted(&format!("{call} --help"))
    )
}

fn linux_shortcut(host: &dyn Host, remove: bool) -> String {
    let places = "set -e; data=\"${XDG_DATA_HOME:-$HOME/.local/share}\"; home=\"$data/physiqz\"; \
                  desk=$(xdg-user-dir DESKTOP 2>/dev/null || echo \"$HOME/Desktop\")";
    if remove {
        return format!(
            "{places}; rm -f \"$data/applications/physiqz.desktop\" \"$desk/physiqz.desktop\" \"$home/open.sh\" \"$home/icon.svg\" \
             \"$data/applications/tech.kotan.physiqz_lab.desktop\" \"$desk/physiqz-lab.desktop\"; rmdir \"$home\" 2>/dev/null || true"
        );
    }
    format!(
        "{places}; {}; mkdir -p \"$home\" \"$data/applications\"; printf '%s' {} > \"$home/icon.svg\"; \
         open > \"$home/open.sh\"; chmod +x \"$home/open.sh\"; \
         entry=\"$data/applications/physiqz.desktop\"; \
         printf '%s\\n' '[Desktop Entry]' 'Type=Application' 'Name=physiqz' 'Comment=Physics on the command line' \
         'Comment[tr]=Komut satırında fizik' \"Exec=\\\"$home/open.sh\\\"\" \"Icon=$home/icon.svg\" 'Terminal=true' \
         'Categories=Education;Science;Physics;' > \"$entry\"; \
         if [ -d \"$desk\" ] && [ \"$desk\" != \"$HOME\" ]; then cp \"$entry\" \"$desk/physiqz.desktop\"; chmod +x \"$desk/physiqz.desktop\"; \
         gio set \"$desk/physiqz.desktop\" metadata::trusted true 2>/dev/null || true; fi",
        sh_open(host),
        sh_quoted(include_str!("icon.svg").trim())
    )
}

fn macos_shortcut(host: &dyn Host, remove: bool) -> String {
    let file = "\"$HOME/Desktop/physiqz.command\"";
    if remove {
        return format!("rm -f {file}");
    }
    format!("set -e; {}; open > {file}; chmod +x {file}", sh_open(host))
}

fn windows_shortcut(host: &dyn Host, remove: bool) -> String {
    let places = "$ErrorActionPreference='Stop'; $shell=New-Object -ComObject WScript.Shell; \
                  $home2=Join-Path $env:LOCALAPPDATA 'physiqz'; $q=[string][char]34; \
                  $all='Programs','Desktop' | ForEach-Object { [Environment]::GetFolderPath($_) }";
    if remove {
        return format!(
            "{places}; foreach ($p in $all) {{ foreach ($n in 'physiqz.lnk','Physiqz Lab.lnk') {{ \
             Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $p $n) }} }}; \
             Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $home2 'icon.ico')"
        );
    }
    let quoted = |t: &str| format!("'{}'", t.trim_start_matches(r"\\?\").replace('\'', "''"));
    let (program, module) = match origin(host) {
        Origin::Pip(python) => (quoted(&python), " -m physiqz"),
        Origin::Cargo | Origin::Archive(_) => (quoted(&host.program()), ""),
        // npm also leaves a script for PowerShell, which Windows may refuse to run.
        Origin::Npm => ("(Get-Command pqz.cmd).Source".into(), ""),
        Origin::Pipx | Origin::Uv => ("(Get-Command pqz.exe).Source".into(), ""),
    };
    format!(
        "{places}; New-Item -ItemType Directory -Force $home2 | Out-Null; $i=Join-Path $home2 'icon.ico'; \
         [IO.File]::WriteAllBytes($i, [Convert]::FromBase64String('{}')); $x={program}; \
         foreach ($p in $all) {{ $l=$shell.CreateShortcut((Join-Path $p 'physiqz.lnk')); $l.TargetPath=$env:ComSpec; \
         $l.Arguments='/k '+$q+$q+$x+$q+'{module} --help'+$q; $l.WorkingDirectory=$env:USERPROFILE; $l.IconLocation=$i; $l.Save() }}",
        include_str!("icon.ico.b64").trim()
    )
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
            self.lab && (path.contains("physiqz_lab") || path.contains("shortcut"))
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
    fn shortcuts_follow_the_installation() {
        let make = |system, program, python, lab, remove| {
            let f = Fake { system, program, python, lab, calls: RefCell::default() };
            shortcut(&f, remove).unwrap();
            f.calls.into_inner().remove(0)
        };
        assert!(make("linux", "npm", None, false, false).contains("command -v pqz"));
        assert!(make("linux", "/h/.cargo/bin/pqz", None, false, false).contains("/h/.cargo/bin/pqz"));
        assert!(make("linux", "/usr/bin/python3", Some("/v/bin/python"), false, false).contains("-m physiqz --help"));
        assert!(make("macos", "npm", None, false, false).contains("physiqz.command"));
        assert!(make("windows", "npm", None, false, false).contains("pqz.cmd"));
        assert!(make("windows", r"\\?\C:\c\.cargo\bin\pqz.exe", None, false, false).contains(r"$x='C:\c\.cargo"));
        assert!(make("windows", "p", Some(r"C:\py\python.exe"), false, true).contains("Remove-Item"));
        assert!(make("linux", "npm", None, true, false).ends_with("physiqz-lab/shortcut.sh"));
        assert!(make("windows", "npm", None, true, false).ends_with("shortcut.ps1"));
    }

    /// The real script in a home of its own, with a program whose folder has a blank and a quotation mark.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_shortcut_on_linux_opens() {
        let home = std::env::temp_dir().join(format!("physiqz shortcut's {}", std::process::id()));
        std::fs::create_dir_all(home.join("Desktop")).unwrap();
        let program = home.join("pqz");
        std::fs::write(&program, "#!/bin/sh\necho \"ready $1\"\n").unwrap();
        let program: &'static str = Box::leak(program.display().to_string().into_boxed_str());
        let f = Fake { system: "linux", program, python: None, lab: false, calls: RefCell::default() };
        let run = |script: String| {
            let mut c = std::process::Command::new("sh");
            c.args(["-c", &script]).env("HOME", &home).env_remove("XDG_DATA_HOME").env("PATH", "/usr/bin:/bin");
            assert!(c.status().unwrap().success(), "{script}");
        };
        run(format!("chmod +x {}", sh_quoted(program)));
        run(linux_shortcut(&f, false));
        let entry = std::fs::read_to_string(home.join("Desktop/physiqz.desktop")).unwrap();
        assert!(entry.contains("Terminal=true") && entry.contains("/physiqz/open.sh"), "{entry}");
        let open = std::process::Command::new(home.join(".local/share/physiqz/open.sh")).env("HOME", &home).env("SHELL", "/bin/true").output().unwrap();
        assert_eq!(String::from_utf8_lossy(&open.stdout), "ready --help\n", "{open:?}");
        run(linux_shortcut(&f, true));
        assert!(!home.join("Desktop/physiqz.desktop").exists() && !home.join(".local/share/physiqz").exists());
        std::fs::remove_dir_all(&home).unwrap();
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
