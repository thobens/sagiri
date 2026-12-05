use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

#[path = "helpers/config.rs"]
mod helper;
use helper::sagiri;

fn out(cmd: &mut Command, input: &str) -> String {
    let o = cmd
        .write_stdin(input)
        .assert()
        .success()
        .get_output()
        .clone();
    String::from_utf8(o.stdout).unwrap()
}

#[test]
fn config_flag_is_used() {
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("c.toml");
    fs::write(&cfg, "allow = [\"198.51.100.7\"]\n").unwrap();
    let kept = out(
        sagiri(dir.path()).arg("--config").arg(&cfg),
        "ip 198.51.100.7\n",
    );
    assert_eq!(kept, "ip 198.51.100.7\n");
    let replaced = out(&mut sagiri(dir.path()), "ip 198.51.100.7\n");
    assert_ne!(replaced, "ip 198.51.100.7\n");
}

#[test]
fn env_config_is_used_and_flag_wins() {
    let dir = TempDir::new().unwrap();
    let env_cfg = dir.path().join("env.toml");
    let flag_cfg = dir.path().join("flag.toml");
    fs::write(&env_cfg, "allow = [\"198.51.100.7\"]\n").unwrap();
    fs::write(&flag_cfg, "").unwrap();
    let input = "ip 198.51.100.7\n";
    assert_eq!(
        out(sagiri(dir.path()).env("SAGIRI_CONFIG", &env_cfg), input),
        input
    );
    let o = out(
        sagiri(dir.path())
            .env("SAGIRI_CONFIG", &env_cfg)
            .arg("--config")
            .arg(&flag_cfg),
        input,
    );
    assert_ne!(o, input);
}

#[test]
fn terms_are_replaced() {
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("c.toml");
    fs::write(&cfg, "terms = [\"Project Falcon\"]\n").unwrap();
    let o = out(
        sagiri(dir.path()).arg("--config").arg(&cfg),
        "about Project Falcon\n",
    );
    assert!(o.starts_with("about ") && !o.contains("Falcon"), "{o}");
}

#[test]
fn missing_flag_file_exits_1_and_names_it() {
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("nope.toml");
    let o = sagiri(dir.path())
        .arg("--config")
        .arg(&missing)
        .write_stdin("a 198.51.100.7\n")
        .assert()
        .code(1)
        .get_output()
        .clone();
    assert!(o.stdout.is_empty());
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(stderr.starts_with("sagiri: "), "{stderr}");
    assert!(stderr.contains(missing.to_str().unwrap()), "{stderr}");
}

#[test]
fn xdg_config_home_is_used() {
    let dir = TempDir::new().unwrap();
    let xdg = dir.path().join("xdg-config");
    fs::create_dir_all(xdg.join("sagiri")).unwrap();
    fs::write(
        xdg.join("sagiri/config.toml"),
        "allow = [\"198.51.100.7\"]\n",
    )
    .unwrap();
    let input = "ip 198.51.100.7\n";
    assert_eq!(
        out(sagiri(dir.path()).env("XDG_CONFIG_HOME", &xdg), input),
        input
    );
}

#[test]
fn unknown_key_exits_1_with_empty_stdout() {
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("c.toml");
    fs::write(&cfg, "allows = [\"hushed\"]\n").unwrap();
    let o = sagiri(dir.path())
        .arg("--config")
        .arg(&cfg)
        .write_stdin("a 198.51.100.7\n")
        .assert()
        .code(1)
        .get_output()
        .clone();
    assert!(o.stdout.is_empty());
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(
        stderr.contains("allows") && stderr.contains("line 1"),
        "{stderr}"
    );
    assert!(!stderr.contains("hushed"), "{stderr}");
}

#[test]
fn overlong_term_exits_1() {
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("c.toml");
    fs::write(&cfg, format!("terms = [\"{}\"]\n", "a".repeat(200_000))).unwrap();
    let o = sagiri(dir.path())
        .arg("--config")
        .arg(&cfg)
        .write_stdin("a 198.51.100.7\n")
        .assert()
        .code(1)
        .get_output()
        .clone();
    assert!(o.stdout.is_empty());
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(stderr.contains("terms[0]"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert!(!stderr.contains("aaaa"), "{stderr}");
}

#[test]
fn rules_array_exits_1() {
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("c.toml");
    fs::write(&cfg, "terms = [\"Acme Corp\"]\nrules = [false]\n").unwrap();
    let o = sagiri(dir.path())
        .arg("--config")
        .arg(&cfg)
        .write_stdin("about Acme Corp\n")
        .assert()
        .code(1)
        .get_output()
        .clone();
    assert!(o.stdout.is_empty());
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(stderr.contains("`rules`"), "{stderr}");
    assert!(!stderr.contains("Acme"), "{stderr}");
}

#[test]
fn rule_toggles_apply() {
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("c.toml");
    fs::write(&cfg, "[rules]\nipv4 = false\n").unwrap();
    let o = out(
        sagiri(dir.path()).arg("--config").arg(&cfg),
        "ip 198.51.100.7 host git.acme.com\n",
    );
    assert!(o.contains("198.51.100.7"), "{o}");
    assert!(!o.contains("git.acme.com"), "{o}");

    fs::write(
        &cfg,
        "terms = [\"Project Falcon\"]\n[rules]\nterm = false\n",
    )
    .unwrap();
    let o = out(
        sagiri(dir.path()).arg("--config").arg(&cfg),
        "about Project Falcon\n",
    );
    assert_eq!(o, "about Project Falcon\n");
}

/// The value of each SSN line of [`SSN_INPUT`], without the text before it.
const SSN_VALUES: [&str; 3] = ["078-05-1120", "219 09 9999", "219099999"];
const SSN_INPUT: &str = "a 078-05-1120\nb 219 09 9999\nSSN: 219099999\n";

/// True if the nine digits of `d` are a valid SSN: area not `000`, `666` or `9xx`, group
/// not `00`, serial not `0000`.
fn ssn_fields_valid(d: &str) -> bool {
    let area: u32 = d[0..3].parse().unwrap();
    area != 0 && area != 666 && area < 900 && &d[3..5] != "00" && &d[5..9] != "0000"
}

#[test]
fn ssn_off_by_default() {
    let dir = TempDir::new().unwrap();
    assert_eq!(out(&mut sagiri(dir.path()), SSN_INPUT), SSN_INPUT);
    // The AHV number is on by default.
    let o = out(&mut sagiri(dir.path()), "AHV 756.1234.5678.97\n");
    assert!(o.starts_with("AHV 756."), "{o}");
    assert_ne!(o, "AHV 756.1234.5678.97\n");
}

#[test]
fn ssn_detected_when_enabled() {
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("c.toml");
    fs::write(&cfg, "[identifiers]\nenabled = [\"us_ssn\"]\n").unwrap();
    let o = out(sagiri(dir.path()).arg("--config").arg(&cfg), SSN_INPUT);
    for ((line, input), value) in o.lines().zip(SSN_INPUT.lines()).zip(SSN_VALUES) {
        let (prefix, _) = input.split_at(input.len() - value.len());
        let replaced = line.strip_prefix(prefix).unwrap();
        assert_ne!(replaced, value);
        // The separators stay where they were.
        let shape = |s: &str| -> String {
            s.chars()
                .map(|c| if c.is_ascii_digit() { '9' } else { c })
                .collect()
        };
        assert_eq!(shape(replaced), shape(value), "{line}");
        let digits: String = replaced.chars().filter(char::is_ascii_digit).collect();
        assert!(ssn_fields_valid(&digits), "{line}");
    }
    // Only the formats named: the AHV number stays.
    let o = out(
        sagiri(dir.path()).arg("--config").arg(&cfg),
        "AHV 756.1234.5678.97\n",
    );
    assert_eq!(o, "AHV 756.1234.5678.97\n");
}

#[test]
fn unknown_identifier_exits_1_without_the_id() {
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("c.toml");
    fs::write(&cfg, "[identifiers]\nenabled = [\"xx_unknown\"]\n").unwrap();
    let o = sagiri(dir.path())
        .arg("--config")
        .arg(&cfg)
        .write_stdin("a 198.51.100.7\n")
        .assert()
        .code(1)
        .get_output()
        .clone();
    assert!(o.stdout.is_empty());
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(stderr.contains("identifiers.enabled[0]"), "{stderr}");
    assert!(!stderr.contains("xx_unknown"), "{stderr}");
}

#[test]
fn identifier_toggle_turns_off_every_format() {
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("c.toml");
    let input = format!("AHV 756.1234.5678.97\n{SSN_INPUT}");
    for src in [
        "[rules]\nidentifier = false\n",
        "[rules]\nidentifier = false\n[identifiers]\nenabled = [\"ch_ahv\", \"us_ssn\"]\n",
    ] {
        fs::write(&cfg, src).unwrap();
        let o = out(sagiri(dir.path()).arg("--config").arg(&cfg), &input);
        assert_eq!(o, input, "{src}");
    }
}

#[test]
fn works_without_home_when_no_config_is_given() {
    let dir = TempDir::new().unwrap();
    let o = out(
        sagiri(dir.path())
            .env_remove("HOME")
            .env_remove("XDG_CONFIG_HOME"),
        "ip 198.51.100.7\n",
    );
    assert_ne!(o, "ip 198.51.100.7\n");
}

fn config_with_mode(dir: &Path, content: &str, mode: u32) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let cfg = dir.join("c.toml");
    fs::write(&cfg, content).unwrap();
    fs::set_permissions(&cfg, fs::Permissions::from_mode(mode)).unwrap();
    cfg
}

#[test]
fn readable_config_with_terms_warns() {
    let dir = TempDir::new().unwrap();
    let cfg = config_with_mode(dir.path(), "terms = [\"Project Falcon\"]\n", 0o644);
    let o = sagiri(dir.path())
        .arg("--config")
        .arg(&cfg)
        .write_stdin("about Project Falcon\n")
        .assert()
        .success()
        .get_output()
        .clone();
    let stdout = String::from_utf8(o.stdout).unwrap();
    assert!(
        stdout.starts_with("about ") && !stdout.contains("Falcon"),
        "{stdout}"
    );
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(stderr.contains(cfg.to_str().unwrap()), "{stderr}");
    assert!(stderr.contains("0600"), "{stderr}");
    assert!(!stderr.contains("Falcon"), "{stderr}");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
}

#[test]
fn private_config_with_terms_is_silent() {
    let dir = TempDir::new().unwrap();
    let cfg = config_with_mode(dir.path(), "terms = [\"Project Falcon\"]\n", 0o600);
    sagiri(dir.path())
        .arg("--config")
        .arg(&cfg)
        .write_stdin("about Project Falcon\n")
        .assert()
        .success()
        .stderr("");
}

#[test]
fn readable_config_without_terms_is_silent() {
    let dir = TempDir::new().unwrap();
    let cfg = config_with_mode(dir.path(), "allow = [\"198.51.100.7\"]\n", 0o644);
    sagiri(dir.path())
        .arg("--config")
        .arg(&cfg)
        .write_stdin("ip 198.51.100.7\n")
        .assert()
        .success()
        .stdout("ip 198.51.100.7\n")
        .stderr("");
}
