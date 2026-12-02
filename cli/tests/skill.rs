//! `gram-frame skill`: install, list, check and remove the embedded agent skill (ADR-006 2.6).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use gram_frame::lower;
use gram_value::Value;

struct Env {
    home: PathBuf,
    cwd: PathBuf,
}

impl Env {
    fn new(name: &str) -> Env {
        let base = std::env::temp_dir().join(format!("gram-frame-skill-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (home, cwd) = (base.join("home"), base.join("project"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        Env { home, cwd }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_gram-frame"))
            .arg("skill")
            .args(args)
            .env("HOME", &self.home)
            .env_remove("XDG_CONFIG_HOME")
            .current_dir(&self.cwd)
            .output()
            .unwrap()
    }

    fn user_dir(&self, agent_dir: &str) -> PathBuf {
        self.home.join(agent_dir).join("skills/gram-frame")
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn install_list_check_and_remove_round_trip() {
    let e = Env::new("round");
    fs::create_dir_all(e.home.join(".claude")).unwrap();
    fs::create_dir_all(e.home.join(".cursor")).unwrap();

    let o = e.run(&["list"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(out(&o).contains("claude-code: not installed (user: "), "{}", out(&o));

    let o = e.run(&["install"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    for dir in [".claude", ".cursor"] {
        let skill = e.user_dir(dir);
        assert!(skill.join("SKILL.md").is_file());
        assert!(skill.join(".gram-frame-installed").is_file());
    }
    let text = fs::read_to_string(e.user_dir(".claude").join("SKILL.md")).unwrap();
    assert!(text.contains(&format!("version: {}", env!("CARGO_PKG_VERSION"))), "the version is stamped");
    assert!(!text.contains("{{version}}"));

    let o = e.run(&["check"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(out(&o).contains("claude-code: up to date"), "{}", out(&o));

    fs::write(e.user_dir(".claude").join("SKILL.md"), "edited").unwrap();
    fs::write(e.user_dir(".claude").join("stray"), "").unwrap();
    let o = e.run(&["check"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(out(&o).contains("claude-code: drifted"));
    assert!(out(&o).contains("  differs: SKILL.md"));
    assert!(out(&o).contains("  extra: stray"));
    assert!(out(&o).contains("cursor: up to date"));

    // Installing again replaces the drifted copy whole.
    assert_eq!(e.run(&["install"]).status.code(), Some(0));
    assert_eq!(e.run(&["check"]).status.code(), Some(0));
    assert!(!e.user_dir(".claude").join("stray").exists());

    let o = e.run(&["remove"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(!e.user_dir(".claude").exists());
    assert!(out(&e.run(&["list"])).contains("claude-code: not installed"));
}

#[test]
fn an_unmarked_directory_is_refused_and_nothing_else_changes() {
    let e = Env::new("foreign");
    fs::create_dir_all(e.home.join(".claude")).unwrap();
    fs::create_dir_all(e.home.join(".cursor")).unwrap();
    fs::create_dir_all(e.user_dir(".cursor")).unwrap();
    fs::write(e.user_dir(".cursor").join("mine.txt"), "keep").unwrap();

    let o = e.run(&["install"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("refusing to touch"), "{}", err(&o));
    assert!(err(&o).contains("no .gram-frame-installed marker"));
    assert!(!e.user_dir(".claude").exists(), "claude-code was not installed either");
    assert!(e.user_dir(".cursor").join("mine.txt").exists());
    assert_eq!(e.run(&["remove"]).status.code(), Some(1));
    assert!(e.user_dir(".cursor").join("mine.txt").exists());

    let o = e.run(&["install", "--force"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(!e.user_dir(".cursor").join("mine.txt").exists());
    assert!(e.user_dir(".cursor").join("SKILL.md").exists());
}

#[test]
fn project_scope_is_separate_from_user_scope() {
    let e = Env::new("scopes");
    fs::create_dir_all(e.home.join(".claude")).unwrap();
    fs::create_dir_all(e.cwd.join(".claude")).unwrap();

    assert_eq!(e.run(&["install"]).status.code(), Some(0));
    assert!(e.run(&["list", "--here"]).stdout.starts_with(b"claude-code: not installed (project: "));
    assert_eq!(e.run(&["install", "--here"]).status.code(), Some(0));
    let project = e.cwd.join(".claude/skills/gram-frame");
    assert!(project.join("SKILL.md").is_file());

    assert_eq!(e.run(&["remove"]).status.code(), Some(0));
    assert!(!e.user_dir(".claude").exists());
    assert!(project.join("SKILL.md").is_file(), "the project copy is untouched");
    assert!(out(&e.run(&["check", "--here"])).contains("claude-code: up to date (project: "));
}

#[test]
fn here_needs_an_agent_directory_unless_one_is_named() {
    let e = Env::new("here");
    let o = e.run(&["install", "--here"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("name one with --agent"), "{}", err(&o));
    assert!(!e.cwd.join(".claude").exists());

    let o = e.run(&["install", "--here", "--agent", "claude-code"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(e.cwd.join(".claude/skills/gram-frame/SKILL.md").is_file());

    let o = e.run(&["install", "--here", "--agent", "agents"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(e.cwd.join(".agents/skills/gram-frame/SKILL.md").is_file());

    let o = e.run(&["install", "--here", "--agent", "junie"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("no known project-level skills directory"));
}

#[test]
fn a_named_agent_is_a_target_even_when_not_detected() {
    let e = Env::new("named");
    let o = e.run(&["install", "--agent", "Claude-Code"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(e.user_dir(".claude").join("SKILL.md").is_file());
}

#[test]
fn usage_errors_exit_two_and_no_agents_exits_one() {
    let e = Env::new("usage");
    let o = e.run(&["list"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("no supported agents detected"));
    assert!(err(&o).contains("valid agents: agents, claude-code, cursor,"));

    let o = e.run(&["list", "--agent", "nope"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("unknown agent: 'nope'"));

    assert_eq!(e.run(&["list", "--force", "--agent", "cursor"]).status.code(), Some(2));
    assert_eq!(e.run(&["check", "--force", "--agent", "cursor"]).status.code(), Some(2));
    assert_eq!(e.run(&["frobnicate"]).status.code(), Some(2));
}

#[test]
fn opencode_follows_xdg_config_home() {
    let e = Env::new("xdg");
    let xdg = e.home.join("cfg");
    fs::create_dir_all(xdg.join("opencode")).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_gram-frame"))
        .args(["skill", "install"])
        .env("HOME", &e.home)
        .env("XDG_CONFIG_HOME", &xdg)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(xdg.join("opencode/skills/gram-frame/SKILL.md").is_file());
}

#[test]
fn the_skill_mentions_every_diagnostic_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let vocab = fs::read_to_string(root.join("conformance/vocabulary.gram")).unwrap();
    let codes: Vec<String> = lower(&vocab)
        .frame
        .rows()
        .iter()
        .filter(|r| r.id.as_deref() == Some("codes"))
        .flat_map(|r| match r.props.get("names") {
            Some(Value::Array(items)) => items.iter().filter_map(|v| if let Value::String(s) = v { Some(s.clone()) } else { None }).collect(),
            _ => Vec::new(),
        })
        .collect();
    assert!(codes.len() >= 10, "found {codes:?}");
    let skill = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("skills/gram-frame/SKILL.md")).unwrap();
    for code in codes {
        assert!(skill.contains(&format!("`{code}`")), "SKILL.md does not mention `{code}`");
    }
}
