mod i3;
mod polybar;
mod waybar;
mod widgets;

use std::{
    env, fs,
    io::{self, BufRead, BufReader, IsTerminal, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use tempfile::{Builder, NamedTempFile};

use crate::battery;

#[derive(Clone, Copy)]
enum Position {
    Left,
    Center,
    Right,
}

impl Position {
    fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Waybar,
    Quickshell,
    Eww,
    Sway,
    I3,
    Polybar,
    Ironbar,
    Tray,
    Cli,
}

impl Panel {
    const BARS: [Self; 7] = [
        Self::Waybar,
        Self::Quickshell,
        Self::Eww,
        Self::Sway,
        Self::I3,
        Self::Polybar,
        Self::Ironbar,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Waybar => "Waybar",
            Self::Quickshell => "Quickshell",
            Self::Eww => "Eww",
            Self::Sway => "Swaybar",
            Self::I3 => "i3bar",
            Self::Polybar => "Polybar",
            Self::Ironbar => "Ironbar",
            Self::Tray => "System tray (KDE Plasma, GNOME with AppIndicator, SNI hosts)",
            Self::Cli => "CLI only (scripts and other panels)",
        }
    }

    fn programs(self) -> &'static [&'static str] {
        match self {
            Self::Waybar => &["waybar"],
            Self::Quickshell => &["quickshell", "qs"],
            Self::Eww => &["eww"],
            Self::Sway => &["swaybar", "sway"],
            Self::I3 => &["i3bar", "i3"],
            Self::Polybar => &["polybar"],
            Self::Ironbar => &["ironbar"],
            Self::Tray | Self::Cli => &[],
        }
    }

    fn defaults(self, session: &Session) -> Vec<PathBuf> {
        let paths: &[&str] = match self {
            Self::Waybar => &["waybar/config", "waybar/config.jsonc"],
            Self::Quickshell => &["quickshell/shell.qml"],
            Self::Eww => &["eww/eww.yuck"],
            Self::Sway => &["sway/config"],
            Self::I3 => &["i3/config"],
            Self::Polybar => &["polybar/config.ini", "polybar/config"],
            Self::Ironbar => &[
                "ironbar/config.corn",
                "ironbar/config.toml",
                "ironbar/config.json",
                "ironbar/config.yaml",
            ],
            _ => &[],
        };
        let mut candidates: Vec<_> = paths.iter().map(|p| session.config.join(p)).collect();
        if self == Self::Quickshell
            && let Ok(entries) = fs::read_dir(session.config.join("quickshell"))
        {
            let mut profiles: Vec<_> = entries
                .flatten()
                .map(|entry| entry.path().join("shell.qml"))
                .collect();
            profiles.sort();
            candidates.extend(profiles);
        }
        match self {
            Self::Sway => candidates.push(session.home.join(".sway/config")),
            Self::I3 => candidates.push(session.home.join(".i3/config")),
            _ => {}
        }
        candidates
    }
}

struct ProcessInfo {
    pid: u32,
    args: Vec<String>,
    directory: PathBuf,
}

impl ProcessInfo {
    fn find() -> Vec<Self> {
        let uid = fs::metadata("/proc/self").map(|meta| meta.uid()).ok();
        let Ok(entries) = fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|entry| {
                let pid = entry.file_name().to_str()?.parse().ok()?;
                let path = entry.path();
                if Some(fs::metadata(&path).ok()?.uid()) != uid {
                    return None;
                }
                let args = fs::read(path.join("cmdline")).ok()?;
                let args: Vec<_> = std::str::from_utf8(&args)
                    .ok()?
                    .split_terminator('\0')
                    .map(str::to_owned)
                    .collect();
                let program = Path::new(args.first()?).file_name()?.to_str()?;
                if Panel::BARS
                    .iter()
                    .all(|panel| !panel.programs().contains(&program))
                {
                    return None;
                }
                Some(Self {
                    pid,
                    args,
                    directory: fs::read_link(path.join("cwd")).ok()?,
                })
            })
            .collect()
    }

    fn matches(&self, programs: &[&str]) -> bool {
        Path::new(&self.args[0])
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|program| programs.contains(&program))
    }

    fn option(&self, flags: &[&str]) -> Option<&str> {
        self.args
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(index, arg)| {
                flags.iter().find_map(|flag| {
                    if arg == flag {
                        self.args.get(index + 1).map(String::as_str)
                    } else {
                        arg.split_once('=')
                            .filter(|(key, _)| key == flag)
                            .map(|(_, value)| value)
                    }
                })
            })
    }

    fn config_path(&self, panel: Panel, xdg: &Path) -> Option<PathBuf> {
        match panel {
            Panel::Quickshell => {
                if let Some(path) = self.option(&["--path", "-p"]) {
                    let path = self.directory.join(path);
                    return Some(if path.is_dir() {
                        path.join("shell.qml")
                    } else {
                        path
                    });
                }
                let profile = self.option(&["--config", "-c"])?;
                Some(xdg.join("quickshell").join(profile).join("shell.qml"))
            }
            Panel::Eww => Some(
                self.directory
                    .join(self.option(&["--config", "-c"])?)
                    .join("eww.yuck"),
            ),
            _ => Some(self.directory.join(self.option(&["--config", "-c"])?)),
        }
    }
}

struct Session {
    home: PathBuf,
    config: PathBuf,
    binary: String,
    running: Vec<ProcessInfo>,
}

impl Session {
    fn new() -> battery::Result<Self> {
        let home: PathBuf = env::var_os("HOME").ok_or("HOME is not set.")?.into();
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        let binary = env::current_exe()?
            .into_os_string()
            .into_string()
            .map_err(|_| "The executable path must be UTF-8.")?;
        if binary.contains(['\n', '\r']) {
            return Err("The executable path cannot include line breaks.".into());
        }
        Ok(Self {
            home,
            config,
            binary,
            running: ProcessInfo::find(),
        })
    }

    fn candidates(&self, panel: Panel) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let process_paths = self
            .running
            .iter()
            .filter(|process| process.matches(panel.programs()))
            .filter_map(|process| process.config_path(panel, &self.config));
        for path in process_paths.chain(panel.defaults(self)) {
            if path.is_file() && !paths.contains(&path) {
                paths.push(path);
            }
        }
        paths
    }
}

struct Console(Box<dyn BufRead>);

impl Console {
    fn open() -> battery::Result<Self> {
        if io::stdin().is_terminal() {
            return Ok(Self(Box::new(io::stdin().lock())));
        }
        let tty = fs::File::open("/dev/tty").map_err(|_| {
            "Panel setup requires an interactive terminal. Run mouse-battery --setup from your desktop session."
        })?;
        Ok(Self(Box::new(BufReader::new(tty))))
    }

    fn ask(&mut self, prompt: &str) -> io::Result<Option<String>> {
        print!("{prompt}");
        io::stdout().flush()?;
        let mut answer = String::new();
        if self.0.read_line(&mut answer)? == 0 {
            return Ok(None);
        }
        Ok(Some(answer.trim().to_owned()))
    }

    fn choose(
        &mut self,
        title: &str,
        options: &[String],
        default: usize,
    ) -> io::Result<Option<usize>> {
        println!("\n{title}");
        for (index, option) in options.iter().enumerate() {
            let hint = if index == default { " (default)" } else { "" };
            println!("  {}. {option}{hint}", index + 1);
        }
        loop {
            match self.ask("Choose a number, or q to skip: ")? {
                None => return Ok(None),
                Some(value) if value == "q" => return Ok(None),
                Some(value) if value.is_empty() => return Ok(Some(default)),
                Some(value) => {
                    if let Ok(number) = value.parse::<usize>()
                        && (1..=options.len()).contains(&number)
                    {
                        return Ok(Some(number - 1));
                    }
                    println!("Enter a number from 1 to {}.", options.len());
                }
            }
        }
    }

    fn confirm(&mut self, prompt: &str) -> io::Result<bool> {
        Ok(self
            .ask(&format!("{prompt} [y/N] "))?
            .is_some_and(|answer| matches!(answer.to_ascii_lowercase().as_str(), "y" | "yes")))
    }
}

pub fn run() -> battery::Result<()> {
    let mut console = Console::open()?;
    let tray_available = tray_host_available();
    let session = Session::new()?;
    println!(
        "Mouse Battery setup\nPick where the battery should appear. Run this setup again any time."
    );
    let mut choices = Vec::new();
    let mut other = Vec::new();
    for panel in Panel::BARS {
        let running = session
            .running
            .iter()
            .any(|process| process.matches(panel.programs()));
        let installed = panel.programs().iter().any(|program| on_path(program));
        let hint = if running {
            "running"
        } else if !session.candidates(panel).is_empty() {
            "config found"
        } else if installed {
            "installed"
        } else {
            other.push((panel, "manual setup"));
            continue;
        };
        choices.push((panel, hint));
    }
    choices.sort_by_key(|(_, hint)| *hint != "running");
    if tray_available {
        let after_running = choices
            .iter()
            .take_while(|(_, hint)| *hint == "running")
            .count();
        choices.insert(after_running, (Panel::Tray, "available"));
    } else {
        choices.push((Panel::Tray, ""));
    }
    choices.push((Panel::Cli, ""));
    choices.extend(other);
    let labels: Vec<_> = choices
        .iter()
        .map(|(panel, hint)| {
            if hint.is_empty() {
                panel.title().into()
            } else {
                format!("{} · {hint}", panel.title())
            }
        })
        .collect();
    if let Some(index) = console.choose("Where should Mouse Battery appear?", &labels, 0)? {
        let panel = choices[index].0;
        match panel {
            Panel::Tray => tray(&session, &mut console, tray_available)?,
            Panel::Ironbar => manual(&session, panel),
            Panel::Cli => println!(
                "Use {} --json, --text or --watch.",
                shell_quote(&session.binary)
            ),
            _ => configure_bar(&session, &mut console, panel)?,
        }
    }
    Ok(())
}

fn on_path(program: &str) -> bool {
    env::var_os("PATH").is_some_and(|path| {
        env::split_paths(&path).any(|directory| directory.join(program).is_file())
    })
}

fn config_path(
    session: &Session,
    console: &mut Console,
    panel: Panel,
) -> battery::Result<Option<PathBuf>> {
    let candidates = session.candidates(panel);
    let mut options: Vec<_> = candidates
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    options.extend([
        "Use another config file".into(),
        "Show manual instructions".into(),
    ]);
    let default = if candidates.is_empty() { 1 } else { 0 };
    let Some(choice) = console.choose("Which config should be used?", &options, default)? else {
        return Ok(None);
    };
    if choice < candidates.len() {
        return Ok(Some(candidates[choice].canonicalize()?));
    }
    if choice == candidates.len()
        && let Some(path) = console
            .ask("Path to the config file: ")?
            .filter(|path| !path.is_empty())
    {
        let path = path
            .strip_prefix("~/")
            .map_or_else(|| PathBuf::from(&path), |path| session.home.join(path));
        let path = path
            .canonicalize()
            .map_err(|error| format!("Could not open {}: {error}", path.display()))?;
        if !path.is_file() {
            return Err(format!(
                "Select a regular config file. {} is not a file.",
                path.display()
            )
            .into());
        }
        return Ok(Some(path));
    }
    if choice == candidates.len() + 1 {
        manual(session, panel);
    }
    Ok(None)
}

fn position(console: &mut Console, center: bool) -> io::Result<Option<Position>> {
    let mut sides = vec![Position::Left, Position::Right];
    if center {
        sides.insert(1, Position::Center);
    }
    let names = sides
        .iter()
        .map(|position| position.name().to_owned())
        .collect::<Vec<_>>();
    let title = if center {
        "Which section should show the battery?"
    } else {
        "Which end of the existing status line should show the battery?"
    };
    Ok(console
        .choose(title, &names, sides.len() - 1)?
        .map(|index| sides[index]))
}

fn configure_bar(session: &Session, console: &mut Console, panel: Panel) -> battery::Result<()> {
    let Some(path) = config_path(session, console, panel)? else {
        return Ok(());
    };
    let original = fs::read_to_string(&path)?;
    if matches!(panel, Panel::Eww | Panel::Quickshell) {
        if let Err(error) = configure_widget(session, console, panel, &path, &original) {
            eprintln!("Could not set up {} automatically. {error}", panel.title());
            manual(session, panel);
        }
        return Ok(());
    }
    let updated = match panel {
        Panel::Waybar => configure_waybar(session, console, &original),
        Panel::Polybar => configure_polybar(session, console, &original),
        Panel::Sway | Panel::I3 => configure_i3(session, console, &original),
        _ => unreachable!(),
    };
    match updated {
        Ok(Some(updated)) => match confirm_edit(console, &path, &original, &updated) {
            Ok(true) => offer_reload(session, console, panel, &path)?,
            Ok(false) => {}
            Err(error) => {
                eprintln!("Could not update {}. {error}", path.display());
                manual(session, panel);
            }
        },
        Ok(None) => {}
        Err(error) => {
            eprintln!("Automatic placement is unavailable for this file. {error}");
            manual(session, panel);
        }
    }
    Ok(())
}

fn offer_reload(
    session: &Session,
    console: &mut Console,
    panel: Panel,
    path: &Path,
) -> io::Result<()> {
    let command = match panel {
        Panel::Waybar => {
            let mut command = Command::new("kill");
            command.arg("-USR2");
            let defaults = panel.defaults(session);
            for process in ProcessInfo::find()
                .iter()
                .filter(|process| process.matches(panel.programs()))
            {
                let config = process
                    .config_path(panel, &session.config)
                    .or_else(|| defaults.iter().find(|path| path.is_file()).cloned());
                if config
                    .and_then(|config| config.canonicalize().ok())
                    .as_deref()
                    == Some(path)
                {
                    command.arg(process.pid.to_string());
                }
            }
            (command.get_args().count() > 1).then_some(command)
        }
        Panel::Sway if env::var_os("SWAYSOCK").is_some() => {
            let mut command = Command::new("swaymsg");
            command.arg("reload");
            Some(command)
        }
        Panel::I3 if env::var_os("DISPLAY").is_some() && on_path("i3-msg") => {
            let mut command = Command::new("i3-msg");
            command.arg("reload");
            Some(command)
        }
        Panel::Eww if on_path("eww") => path
            .ancestors()
            .skip(1)
            .find(|parent| parent.join("eww.yuck").is_file())
            .map(|directory| {
                let mut command = Command::new("eww");
                command.arg("--config").arg(directory).arg("reload");
                command
            }),
        _ => None,
    };
    if let Some(mut command) = command
        && console.confirm(&format!("Request a reload of {} now?", panel.title()))?
    {
        match command.status() {
            Ok(status) if status.success() => {
                println!("Reload requested.");
                return Ok(());
            }
            Ok(status) => eprintln!("Reload returned {status}."),
            Err(error) => eprintln!("Could not request a reload. {error}"),
        }
    }
    println!("Reload or restart {} to show the battery.", panel.title());
    Ok(())
}

fn configure_waybar(
    session: &Session,
    console: &mut Console,
    source: &str,
) -> battery::Result<Option<String>> {
    let config = waybar::Config::parse(source)?;
    let mut labels = config.labels();
    let count = labels.len();
    let indexes = if count > 1 {
        labels.push("All bars in this file".into());
        match console.choose("Which Waybar instance?", &labels, 0)? {
            None => return Ok(None),
            Some(index) if index == count => (0..count).collect(),
            Some(index) => vec![index],
        }
    } else {
        vec![0]
    };
    position(console, true)?
        .map(|position| config.edit(&indexes, position, &session.binary))
        .transpose()
}

fn configure_polybar(
    session: &Session,
    console: &mut Console,
    source: &str,
) -> battery::Result<Option<String>> {
    let config = polybar::Config::parse(source)?;
    let labels = config.labels();
    let selected = if labels.len() == 1 {
        Some(0)
    } else {
        console.choose("Which Polybar section?", &labels, 0)?
    };
    let Some(index) = selected else {
        return Ok(None);
    };
    position(console, true)?
        .map(|position| config.edit(index, position, &session.binary))
        .transpose()
}

fn configure_i3(
    session: &Session,
    console: &mut Console,
    source: &str,
) -> battery::Result<Option<String>> {
    let config = i3::Config::parse(source);
    let labels = config.labels();
    let selected = match labels.len() {
        0 => return Err("No local status_command was found inside a bar block.".into()),
        1 => Some(0),
        _ => console.choose(
            "Which status command should include Mouse Battery?",
            &labels,
            0,
        )?,
    };
    let Some(index) = selected else {
        return Ok(None);
    };
    position(console, false)?
        .map(|position| config.edit(index, position, &session.binary))
        .transpose()
}

fn configure_widget(
    session: &Session,
    console: &mut Console,
    panel: Panel,
    path: &Path,
    original: &str,
) -> battery::Result<()> {
    let (file, marker, usage, contents, managed) = if panel == Panel::Eww {
        (
            widgets::EWW_FILE,
            widgets::EWW_MARKER,
            widgets::EWW_WIDGET,
            widgets::eww(&session.binary),
            ";; Generated by Mouse Battery\n",
        )
    } else {
        (
            widgets::QML_FILE,
            widgets::QML_MARKER,
            widgets::QML_WIDGET,
            widgets::qml(&session.binary),
            "// Generated by Mouse Battery\n",
        )
    };
    let target = path.with_file_name(file);
    if target == path {
        return Err(
            "Select the file that declares the panel, not the Mouse Battery component.".into(),
        );
    }

    let marked = widgets::insert_at_marker(original, marker, usage)?;
    let can_place = marked.is_some();
    let updated = marked.map(|mut contents| {
        if panel == Panel::Eww
            && !original
                .lines()
                .any(|line| line.trim() == widgets::EWW_INCLUDE)
        {
            contents = format!("{}\n{contents}", widgets::EWW_INCLUDE);
        }
        contents
    });
    println!("Widget file: {}", target.display());
    if can_place {
        println!("Placement: the marker in {}", path.display());
    }
    if !console.confirm("Continue with this setup?")? {
        return Ok(());
    }

    write_managed(&target, &contents, managed)?;
    if let Some(updated) = updated {
        apply_edit(path, original, &updated)?;
        if panel == Panel::Eww {
            offer_reload(session, console, panel, path)?;
        } else {
            println!(
                "Quickshell can reload this change automatically. Restart your shell if the widget does not appear."
            );
        }
    } else {
        println!(
            "Add {usage} where you want the widget to appear, or put this marker on its own line and rerun setup:\n  {marker}"
        );
        if panel == Panel::Eww {
            println!(
                "Add {} at the top of that Yuck file, then reload Eww.",
                widgets::EWW_INCLUDE
            );
        }
    }
    Ok(())
}

fn confirm_edit(
    console: &mut Console,
    path: &Path,
    before: &str,
    after: &str,
) -> battery::Result<bool> {
    if before == after {
        println!("Already configured in {}.", path.display());
        return Ok(false);
    }
    println!(
        "Config to update: {}\nA backup will be saved next to it.",
        path.display()
    );
    if console.confirm("Apply the change?")? {
        apply_edit(path, before, after)?;
        return Ok(true);
    }
    Ok(false)
}

fn apply_edit(path: &Path, before: &str, after: &str) -> battery::Result<()> {
    let parent = path
        .parent()
        .ok_or("The config file must have a parent directory.")?;
    if fs::read_to_string(path)? != before {
        return Err(
            "The config changed during setup. Run setup again to use the latest version.".into(),
        );
    }
    let mut backup = Builder::new()
        .prefix(".mouse-battery-")
        .suffix(".bak")
        .tempfile_in(parent)?;
    backup.write_all(before.as_bytes())?;
    backup.as_file().sync_all()?;
    let (_, backup_path) = backup.keep()?;
    println!("Backup: {}", backup_path.display());
    let mut file = NamedTempFile::new_in(parent)?;
    file.as_file()
        .set_permissions(fs::metadata(path)?.permissions())?;
    file.write_all(after.as_bytes())?;
    file.as_file().sync_all()?;
    if fs::read_to_string(path)? != before {
        return Err("The config changed during setup. The newer file was kept.".into());
    }
    file.persist(path)?;
    println!("Updated {}.", path.display());
    Ok(())
}

fn write_managed(path: &Path, contents: &str, header: &str) -> battery::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => {
            let previous = fs::read_to_string(path)?;
            if previous == contents {
                return Ok(());
            }
            if !previous.starts_with(header) {
                return Err(format!(
                    "{} already exists. Move it before running setup.",
                    path.display()
                )
                .into());
            }
            return apply_edit(path, &previous, contents);
        }
        Ok(_) => return Err(format!("{} is not a regular file.", path.display()).into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let parent = path.parent().ok_or("Missing component directory.")?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    temporary.write_all(contents.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(path)?;
    println!("Created {}.", path.display());
    Ok(())
}

fn tray_host_available() -> bool {
    let watcher = || -> Option<bool> {
        let bus = zbus::blocking::connection::Builder::session()
            .ok()?
            .method_timeout(std::time::Duration::from_secs(1))
            .build()
            .ok()?;
        let proxy = zbus::blocking::Proxy::new(
            &bus,
            "org.kde.StatusNotifierWatcher",
            "/StatusNotifierWatcher",
            "org.kde.StatusNotifierWatcher",
        )
        .ok()?;
        proxy.get_property("IsStatusNotifierHostRegistered").ok()
    };
    watcher().unwrap_or(false)
}

fn tray(session: &Session, console: &mut Console, watcher: bool) -> battery::Result<()> {
    if !watcher {
        println!(
            "No StatusNotifier tray host was detected. On GNOME, enable an AppIndicator extension. On KDE Plasma, enable the System Tray widget."
        );
    }
    if !console.confirm("Start Mouse Battery now and at desktop login?")? {
        return Ok(());
    }
    let directory = session.config.join("autostart");
    fs::create_dir_all(&directory)?;
    let path = directory.join("io.github.Yarous.MouseBattery.desktop");
    let exec = session
        .binary
        .replace('\\', "\\\\\\\\")
        .replace('"', "\\\\\"")
        .replace('$', "\\\\$")
        .replace('`', "\\\\`")
        .replace('%', "%%");
    let header = "# Generated by Mouse Battery\n";
    let contents = format!(
        "{header}[Desktop Entry]\nType=Application\nName=Mouse Battery\nExec=\"{exec}\" --tray\nTerminal=false\n"
    );
    write_managed(&path, &contents, header)?;
    if watcher {
        Command::new(&session.binary)
            .arg("--tray")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        println!("Tray launch requested. The battery appears in the system tray.");
    } else {
        println!(
            "Tray autostart is enabled. After enabling a tray host, run {} --tray.",
            shell_quote(&session.binary)
        );
    }
    Ok(())
}

fn manual(session: &Session, panel: Panel) {
    let binary = shell_quote(&session.binary);
    match panel {
        Panel::Waybar => println!(
            "Merge this into your Waybar config. Keep your existing module list and add custom/mouse-battery to the desired section.\n{}",
            waybar::snippet(&session.binary)
        ),
        Panel::Polybar => println!(
            "Add mouse-battery to modules-left, modules-center or modules-right in your [bar/...] section and add this module:\n{}",
            polybar::snippet(&session.binary)
        ),
        Panel::Sway | Panel::I3 => {
            println!(
                "Inside the bar block use `status_command {binary} --i3bar` for a standalone battery."
            );
            println!(
                "To keep existing blocks, wrap the current command, for example:\n  status_command {binary} --i3bar-wrap right 'i3status'"
            );
        }
        Panel::Ironbar => {
            let module = serde_json::json!({"type":"script","cmd":format!("{binary} --text"),"mode":"poll","interval":5000});
            println!("Add this Ironbar script module to start, center or end.\n{module}");
        }
        Panel::Eww => println!(
            "Save this as {} beside your panel's Yuck file. Add {} at the top and {} in the desired container.\n\n{}",
            widgets::EWW_FILE,
            widgets::EWW_INCLUDE,
            widgets::EWW_WIDGET,
            widgets::eww(&session.binary)
        ),
        Panel::Quickshell => println!(
            "Save this as {} beside your bar's QML file and place {} in its layout.\n\n{}",
            widgets::QML_FILE,
            widgets::QML_WIDGET,
            widgets::qml(&session.binary)
        ),
        _ => {}
    }
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}
