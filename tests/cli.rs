//! End-to-end tests of the command line interface. Stdout is piped, so no
//! colors are emitted and the output can be compared with the goldens
//! captured from the Python version.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_deew");

/// Spawn, retrying while the freshly written binary is still held open by a
/// concurrently forked child (ETXTBSY).
fn spawn_retry(command: &mut Command) -> std::process::Child {
    for _ in 0..50 {
        match command.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            result => return result.unwrap(),
        }
    }
    command.spawn().unwrap()
}

/// Hard link the binary (same filesystem as the temp dirs), else copy it via
/// a temporary name and rename it into place.
#[cfg(target_os = "linux")]
fn install_bin(dest: &Path) {
    if std::fs::hard_link(BIN, dest).is_err() {
        let tmp = dest.with_extension("tmp");
        std::fs::copy(BIN, &tmp).unwrap();
        std::fs::rename(&tmp, dest).unwrap();
    }
}

fn golden(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Run deew with an isolated config home. `stdin` is fed to the process.
fn run_bin(
    bin: &Path,
    config_home: &Path,
    args: &[&str],
    stdin: &str,
    envs: &[(&str, &str)],
) -> Output {
    let mut child = spawn_retry(
        Command::new(bin)
            .args(args)
            .env("XDG_CONFIG_HOME", config_home)
            .env_remove("NO_COLOR")
            .envs(envs.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// Run the real binary; only for tests that never need a config.
fn run(args: &[&str]) -> Output {
    let home = tempfile::tempdir().unwrap();
    run_bin(Path::new(BIN), home.path(), args, "", &[("COLUMNS", "80")])
}

/// A private copy of the binary in its own temp dir, so that the config
/// (which lives next to the executable) never touches target/debug.
#[cfg(target_os = "linux")]
struct Sandbox {
    dir: tempfile::TempDir,
    bin: std::path::PathBuf,
}

#[cfg(target_os = "linux")]
impl Sandbox {
    fn new() -> Sandbox {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let bin = dir
            .path()
            .join(if cfg!(windows) { "deew.exe" } else { "deew" });
        install_bin(&bin);
        std::fs::create_dir(dir.path().join("xdg")).unwrap();
        Sandbox { dir, bin }
    }

    /// Replace the path of the sandboxed deew (as deew shows it) with `[deew]`.
    fn hide_exe(&self, text: &str) -> String {
        let exe = self.bin.canonicalize().unwrap();
        text.replace(exe.to_str().unwrap(), "[deew]")
    }

    fn config(&self) -> std::path::PathBuf {
        self.dir.path().join("config.toml")
    }

    fn run(&self, args: &[&str], stdin: &str) -> Output {
        run_bin(&self.bin, &self.dir.path().join("xdg"), args, stdin, &[])
    }

    /// Run with an empty `PATH`, so that no program of the machine is found.
    fn run_without_path(&self, args: &[&str]) -> Output {
        let empty = self.dir.path().join("xdg");
        let empty = empty.to_str().unwrap();
        run_bin(
            &self.bin,
            &self.dir.path().join("xdg"),
            args,
            "",
            &[("PATH", empty)],
        )
    }
}

#[cfg(target_os = "linux")]
fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn assert_golden(args: &[&str], name: &str, code: i32) {
    let out = run(args);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&golden(name)),
        "stdout of {args:?}"
    );
    assert_eq!(out.status.code(), Some(code), "exit code of {args:?}");
    assert!(out.stderr.is_empty(), "stderr of {args:?}");
}

#[test]
fn help() {
    assert_golden(&["-h"], "help.txt", 0);
    assert_golden(&["--help"], "help.txt", 0);
}

#[test]
fn full_help() {
    assert_golden(&["-fh"], "help_full.txt", 0);
    assert_golden(&["--full-help"], "help_full.txt", 0);
}

#[test]
fn no_args_prints_help_and_exits_1() {
    assert_golden(&[], "no_args.txt", 1);
}

#[test]
fn list_bitrates() {
    assert_golden(&["-lb"], "list_bitrates.txt", 0);
}

#[test]
fn print_logos() {
    assert_golden(&["-pl"], "print_logos.txt", 0);
}

#[test]
fn usage_errors() {
    assert_golden(&["-x"], "err_unknown.txt", 2);
    assert_golden(&["-b", "abc"], "err_invalid_int.txt", 2);
    assert_golden(&["-b"], "err_missing_value.txt", 2);
    assert_golden(&["-d", "-5ms"], "err_negative_value.txt", 2);
    assert_golden(&["foo"], "err_positional.txt", 2);
}

#[test]
fn info_flags_win_over_other_arguments() {
    assert_golden(&["-lb", "-i", "x.mkv"], "list_bitrates.txt", 0);
}

fn template() -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/config_template.toml"))
        .unwrap()
}

#[test]
fn template_matches_python() {
    // spot-check the shape of the template (the v2 layout)
    let t = template();
    assert!(t.starts_with("# Config documentation:\n"));
    assert!(t.contains("\nconfig_version = 2\n"));
    assert!(t.contains("max_instances = '50%'"));
    assert!(t.contains("\n[defaults.bitrates]"));
    assert!(t.ends_with(
        "[gui_web.web_users] # name = 'hash' from deew-web --hash-password, empty: no login\n"
    ));
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;

    /// `-v` with every tool missing (hermetic: nothing of the machine shows).
    /// The programs next to deew and their paths are in `version_shows_the_paths`.
    #[test]
    fn version_lists_the_tools() {
        let sb = Sandbox::new();
        for flag in ["-v", "--version"] {
            let out = sb.run_without_path(&[flag]);
            assert_eq!(out.status.code(), Some(0));
            assert_eq!(
                sb.hide_exe(&stdout(&out)).as_bytes(),
                golden("version.txt"),
                "{flag}"
            );
            assert!(out.stderr.is_empty());
        }
        // the first line is what deew-gui parses
        let first = stdout(&sb.run_without_path(&["-v"]));
        assert_eq!(
            sb.hide_exe(first.lines().next().unwrap()),
            format!("deew     {}  [deew]", env!("CARGO_PKG_VERSION"))
        );
        // no config at all: still works, and no config is created
        let sb2 = Sandbox::new();
        let out = sb2.run_without_path(&["-v"]);
        assert_eq!(out.status.code(), Some(0));
        assert!(
            sb2.hide_exe(&stdout(&out))
                .starts_with(&format!("deew     {}  [deew]\n", env!("CARGO_PKG_VERSION")))
        );
        assert!(stdout(&out).contains("truehdd  not found"));
        assert!(!sb2.config().exists());
    }

    /// A tool next to deew is found, and its path is shown after the version.
    #[test]
    fn version_shows_the_paths() {
        use std::os::unix::fs::PermissionsExt;
        let sb = Sandbox::new();
        let truehdd = sb.dir.path().join("truehdd");
        std::fs::write(
            &truehdd,
            "#!/bin/sh\necho 'truehdd 0.6.2 (truehd library 0.7.2)'\n",
        )
        .unwrap();
        std::fs::set_permissions(&truehdd, std::fs::Permissions::from_mode(0o755)).unwrap();
        // harletty's version comes from `taxonomy`, `--version` is a git hash
        let harletty = sb.dir.path().join("harletty");
        std::fs::write(
            &harletty,
            "#!/bin/sh\n[ \"$1\" = taxonomy ] && echo '{\"schema\":1,\"harletty\":\"0.9.0\",\"taxonomy\":4}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&harletty, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = sb.run_without_path(&["-v"]);
        let text = stdout(&out);
        let line = format!("truehdd  0.6.2  {}", truehdd.display());
        assert!(text.lines().any(|l| l == line), "{text}");
        let line = format!("harletty 0.9.0  {}", harletty.display());
        assert!(text.lines().any(|l| l == line), "{text}");
        // a tool that is not found has no path
        assert!(text.lines().any(|l| l == "DEE      not found"), "{text}");
    }

    #[test]
    fn generate_config_writes_template_without_asking() {
        let sb = Sandbox::new();
        let out = sb.run(&["-gc"], "");
        let text = stdout(&out);
        let path = sb.config();

        assert_eq!(out.status.code(), Some(0), "{text}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), template());
        assert!(!text.contains("Please choose"), "{text}");
        assert!(!text.contains("Location"), "{text}");
        assert!(
            text.ends_with(&format!(
                "\nThe above config has been created at:\n{}\n",
                path.display()
            )),
            "{text}"
        );
        assert!(text.contains(&template()), "{text}");
    }

    #[test]
    fn generate_config_asks_before_overwriting() {
        let sb = Sandbox::new();
        std::fs::write(sb.config(), "# mine\n").unwrap();
        let out = sb.run(&["-gc"], "y\n");
        let text = stdout(&out);
        assert_eq!(out.status.code(), Some(0), "{text}");
        assert!(
            text.contains("config.toml already exists at")
                && text.contains("overwrite it with the defaults? [y/n]: "),
            "{text}"
        );
        assert_eq!(std::fs::read_to_string(sb.config()).unwrap(), template());
    }

    #[test]
    fn generate_config_declined_keeps_the_file() {
        let sb = Sandbox::new();
        std::fs::write(sb.config(), "# mine\n").unwrap();
        let out = sb.run(&["-gc"], "n\n");
        assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
        assert!(stdout(&out).contains("overwrite it with the defaults?"));
        assert_eq!(std::fs::read_to_string(sb.config()).unwrap(), "# mine\n");
    }

    #[test]
    fn generate_config_no_prompt_overwrites_without_asking() {
        let sb = Sandbox::new();
        std::fs::write(sb.config(), "# mine\n").unwrap();
        let out = sb.run(&["-gc", "-np"], "");
        let text = stdout(&out);
        assert_eq!(out.status.code(), Some(0), "{text}");
        assert!(!text.contains("[y/n]"), "{text}");
        assert!(text.contains("Overwriting it (-np)."), "{text}");
        assert_eq!(std::fs::read_to_string(sb.config()).unwrap(), template());
    }

    #[test]
    fn events_file_gets_hello_and_error() {
        let sb = Sandbox::new();
        std::fs::write(sb.config(), template()).unwrap();
        let events = sb.dir.path().join("events.jsonl");
        let mut child = spawn_retry(
            Command::new(&sb.bin)
                .args(["-i", "nope.mkv"])
                .env("XDG_CONFIG_HOME", sb.dir.path().join("xdg"))
                .env("DEEW_EVENTS_FILE", &events)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        );
        child.stdin.take();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
        let text = std::fs::read_to_string(&events).unwrap();
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines[0]["type"], "hello");
        assert_eq!(lines[0]["version"], env!("CARGO_PKG_VERSION"));
        let error = lines.iter().find(|l| l["type"] == "error").unwrap();
        let shown = stdout(&out);
        let message = shown
            .lines()
            .find_map(|l| l.strip_prefix("ERROR: "))
            .unwrap_or_else(|| panic!("{shown}"));
        assert_eq!(error["text"], message);
        assert!(!message.contains('['), "{message}");
        // without the variable nothing is written
        let sb2 = Sandbox::new();
        std::fs::write(sb2.config(), template()).unwrap();
        sb2.run(&["-i", "nope.mkv"], "");
        assert!(!sb2.dir.path().join("events.jsonl").exists());
    }

    #[test]
    fn missing_config_is_auto_created_and_exits_1() {
        let sb = Sandbox::new();
        let out = sb.run(&["-i", "x.mkv"], "");
        let text = stdout(&out);
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert!(text.contains("is missing, creating one..."), "{text}");
        assert_eq!(std::fs::read_to_string(sb.config()).unwrap(), template());
    }

    #[test]
    fn config_without_config() {
        let sb = Sandbox::new();
        let out = sb.run(&["-c"], "");
        let text = stdout(&out);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(
            text,
            format!(
                "Your config location:\n{}\n\nYour current config:\nYou don't have a config currently.\n",
                sb.config().display()
            )
        );
    }

    #[test]
    fn config_with_config() {
        let sb = Sandbox::new();
        let content = "logo = 3\n# [not markup]\n[bold]\n";
        std::fs::write(sb.config(), content).unwrap();
        let out = sb.run(&["-c"], "");
        let text = stdout(&out);
        assert_eq!(out.status.code(), Some(0));
        assert!(
            text.starts_with(&format!(
                "Your config location:\n{}\n\nYour current config:\n",
                sb.config().display()
            )),
            "{text}"
        );
        assert!(
            text.contains("\nYour current config:\nlogo = 3\n# [not markup]\n[bold]\n"),
            "{text}"
        );
    }

    #[test]
    fn missing_config_is_generated() {
        let sb = Sandbox::new();
        let out = sb.run(&["-i", "x.mkv"], "");
        let text = stdout(&out);
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert!(
            text.starts_with("config.toml is missing, creating one...\n"),
            "{text}"
        );
        assert!(!text.contains("Please choose"), "{text}");
        assert_eq!(std::fs::read_to_string(sb.config()).unwrap(), template());
    }

    fn with_config(content: &str, args: &[&str]) -> (Output, String) {
        let sb = Sandbox::new();
        std::fs::write(sb.config(), content).unwrap();
        let out = sb.run(args, "");
        let text = stdout(&out);
        (out, text)
    }

    #[test]
    fn missing_keys_are_listed() {
        let (out, text) = with_config("config_version = 2\nlogo = 0\n", &["-i", "x.mkv"]);
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert_eq!(
            text,
            "ERROR: the following keys are missing from your config file: \
summary_sections, defaults.\n\
Update your config file.\n"
        );
    }

    const V1_CONFIG: &str = include_str!("fixtures/config_v1.toml");

    #[test]
    fn an_old_config_is_migrated_on_load() {
        let sb = Sandbox::new();
        std::fs::write(
            sb.config(),
            V1_CONFIG.replace("max_instances = '50%'", "max_instances = 3"),
        )
        .unwrap();
        let out = sb.run(&["-k"], "");
        let text = stdout(&out);
        assert_eq!(out.status.code(), Some(2), "{text}");
        assert!(
            text.contains(
                "config.toml was updated to the new layout, the old one was saved as config_v1.toml\n"
            ),
            "{text}"
        );
        let backup = sb.dir.path().join("config_v1.toml");
        assert_eq!(
            std::fs::read_to_string(&backup).unwrap(),
            V1_CONFIG.replace("max_instances = '50%'", "max_instances = 3")
        );
        let new = std::fs::read_to_string(sb.config()).unwrap();
        assert!(new.contains("\nconfig_version = 2\n"), "{new}");
        assert!(
            new.contains("    max_instances = 3 # parallel encodes"),
            "{new}"
        );
        // the next run only loads it
        let out = sb.run(&["-k"], "");
        assert!(!stdout(&out).contains("updated to the new layout"));
        assert_eq!(std::fs::read_to_string(sb.config()).unwrap(), new);
    }

    #[test]
    fn migrate_config_option() {
        let sb = Sandbox::new();
        std::fs::write(sb.config(), V1_CONFIG).unwrap();
        let out = sb.run(&["--migrate-config"], "");
        assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
        assert!(stdout(&out).contains("config.toml was updated to the new layout"));
        assert!(sb.dir.path().join("config_v1.toml").exists());
        let out = sb.run(&["--migrate-config"], "");
        assert_eq!(out.status.code(), Some(0));
        assert!(
            stdout(&out).contains("already up to date"),
            "{}",
            stdout(&out)
        );
        // a broken old config: an error, nothing touched
        std::fs::write(sb.config(), "truehdd_warp_mode = 'x'\n").unwrap();
        let out = sb.run(&["--migrate-config"], "");
        assert_ne!(out.status.code(), Some(0));
        assert_eq!(
            std::fs::read_to_string(sb.config()).unwrap(),
            "truehdd_warp_mode = 'x'\n"
        );
        assert!(!sb.dir.path().join("config_v1_2.toml").exists());
    }

    #[test]
    fn unsupported_config_version_is_an_error() {
        let (out, text) = with_config(
            &template().replace("config_version = 2", "config_version = 3"),
            &["-i", "x.mkv"],
        );
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert!(text.contains("unsupported config_version 3"), "{text}");
    }

    #[test]
    fn logo_is_printed_before_the_key_check() {
        let (out, text) = with_config("config_version = 2\nlogo = 3\n", &["-i", "x.mkv"]);
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert!(
            text.starts_with(" ▄▄▄▄▄  ▄▄▄▄▄ ▄▄▄▄▄ ▄▄  ▄▄  ▄▄\n"),
            "{text}"
        );
        assert!(
            text.contains("ERROR: the following keys are missing"),
            "{text}"
        );
        // out of range: no logo
        let (_, text) = with_config("config_version = 2\nlogo = 12\n", &["-i", "x.mkv"]);
        assert!(text.starts_with("ERROR:"), "{text}");
    }

    #[test]
    fn invalid_toml_is_a_clean_error() {
        let (out, text) = with_config("logo = [\n", &["-i", "x.mkv"]);
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert!(
            text.starts_with("ERROR: failed to parse config.toml: "),
            "{text}"
        );
        assert!(text.contains("config.toml"), "{text}");
        assert!(!text.contains("panicked"), "{text}");
    }

    #[test]
    fn type_errors_are_clean_errors() {
        let bad = template().replace("logo = 1", "logo = 'one'");
        let (out, text) = with_config(&bad, &["-i", "x.mkv"]);
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert!(text.starts_with("ERROR: invalid config "), "{text}");
        assert!(!text.contains("panicked"), "{text}");

        let bad = template().replace("    ddp_2_0 = 256\n", "");
        let (out, text) = with_config(&bad, &["-i", "x.mkv"]);
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert!(text.contains("ddp_2_0"), "{text}");
    }

    #[test]
    fn input_is_required_after_config_loading() {
        let (out, text) = with_config(&template().replace("logo = 1", "logo = 0"), &["-k"]);
        assert_eq!(out.status.code(), Some(2), "{text}");
        assert!(
            text.ends_with("deew: error: the following arguments are required: -i/--input\n"),
            "{text}"
        );
        assert!(
            text.starts_with(&format!(
                "deew {}\n\nUSAGE: deew",
                env!("CARGO_PKG_VERSION")
            )),
            "{text}"
        );
    }

    #[test]
    fn info_flags_do_not_need_input_or_config() {
        let sb = Sandbox::new();
        let out = sb.run(&["-lb"], "");
        assert_eq!(out.status.code(), Some(0));
        assert!(!sb.config().exists());
    }
}

#[test]
fn probe_json_is_hidden() {
    for flag in ["-h", "-fh"] {
        let out = Command::new(BIN).arg(flag).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(!text.contains("probe-json"), "{flag}");
    }
    let out = Command::new(BIN).arg("--bogus-flag").output().unwrap();
    assert!(!String::from_utf8_lossy(&out.stdout).contains("probe-json"));
}
