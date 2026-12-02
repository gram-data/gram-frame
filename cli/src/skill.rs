//! `gram-frame skill`: install, list, check and remove the embedded agent skill (ADR-006 2.6).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};

/// The skill's directory name under an agent's skills directory.
const NAME: &str = "gram-frame";
/// Present in a directory this tool wrote; its absence means the directory is not ours.
const MARKER: &str = ".gram-frame-installed";
const TEMPLATE: &str = include_str!("../skills/gram-frame/SKILL.md");

#[derive(Clone, Copy, PartialEq, ValueEnum)]
pub enum Action {
    Install,
    Remove,
    List,
    Check,
}

#[derive(Args)]
pub struct SkillArgs {
    /// What to do
    #[arg(value_enum)]
    action: Action,
    /// Target one agent, whether or not it is detected
    #[arg(long)]
    agent: Option<String>,
    /// Replace or delete a directory this tool did not write (install and remove only)
    #[arg(long)]
    force: bool,
    /// Use project-level skills directories under the current directory
    #[arg(long)]
    here: bool,
}

/// Where a path starts.
#[derive(Clone, Copy)]
enum Base {
    Home,
    /// `$XDG_CONFIG_HOME`, or `$HOME/.config` when it is unset or empty.
    Config,
}

struct Agent {
    name: &'static str,
    /// The directory whose existence marks the agent as detected, from `base`.
    detect: (Base, &'static str),
    /// The user-level skills directory, from `base`.
    skills: (Base, &'static str),
    /// The project-level skills directory and the directory that marks the agent as present, both relative to
    /// the current directory. `None` where the project-level directory is not known.
    project: Option<(&'static str, &'static str)>,
}

const fn a(
    name: &'static str,
    detect: (Base, &'static str),
    skills: (Base, &'static str),
    project: Option<(&'static str, &'static str)>,
) -> Agent {
    Agent { name, detect, skills, project }
}

/// The agents `gram-frame skill` handles, with their user-level and project-level paths. A project-level
/// directory is listed only where it is known; the rest cannot be used with `--here`.
const AGENTS: &[Agent] = &[
    a("agents", (Base::Home, ".agents"), (Base::Home, ".agents/skills"), Some((".agents/skills", ".agents"))),
    a("claude-code", (Base::Home, ".claude"), (Base::Home, ".claude/skills"), Some((".claude/skills", ".claude"))),
    a("cursor", (Base::Home, ".cursor"), (Base::Home, ".cursor/skills"), Some((".cursor/skills", ".cursor"))),
    a("windsurf", (Base::Home, ".codeium/windsurf"), (Base::Home, ".codeium/windsurf/skills"), None),
    a("copilot", (Base::Home, ".copilot"), (Base::Home, ".copilot/skills"), None),
    a("antigravity", (Base::Home, ".gemini/antigravity"), (Base::Home, ".gemini/antigravity/skills"), None),
    a("gemini-cli", (Base::Home, ".gemini"), (Base::Home, ".gemini/skills"), Some((".gemini/skills", ".gemini"))),
    a("cline", (Base::Home, ".cline"), (Base::Home, ".agents/skills"), None),
    a("codex", (Base::Home, ".codex"), (Base::Home, ".codex/skills"), None),
    a("pi", (Base::Home, ".pi/agent"), (Base::Home, ".pi/agent/skills"), None),
    a("opencode", (Base::Config, "opencode"), (Base::Config, "opencode/skills"), None),
    a("junie", (Base::Home, ".junie"), (Base::Home, ".junie/skills"), None),
];

enum State {
    NotInstalled,
    Installed,
    Foreign,
}

impl State {
    fn text(&self) -> &'static str {
        match self {
            State::NotInstalled => "not installed",
            State::Installed => "installed",
            State::Foreign => "foreign (not managed by gram-frame)",
        }
    }
}

/// A target: an agent, the scope it is in, and the directory the skill goes to.
struct Target {
    agent: &'static str,
    scope: &'static str,
    dir: PathBuf,
}

type Fail = (u8, String);

fn home() -> Result<PathBuf, Fail> {
    match std::env::var_os("HOME") {
        Some(h) if !h.is_empty() => Ok(PathBuf::from(h)),
        _ => Err((1, "Error: skill: HOME is not set".into())),
    }
}

fn resolve(base: Base, rel: &str) -> Result<PathBuf, Fail> {
    let root = match base {
        Base::Home => home()?,
        Base::Config => match std::env::var_os("XDG_CONFIG_HOME") {
            Some(x) if !x.is_empty() => PathBuf::from(x),
            _ => home()?.join(".config"),
        },
    };
    Ok(root.join(rel))
}

fn valid_agents() -> String {
    format!("valid agents: {}", AGENTS.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))
}

fn targets(args: &SkillArgs) -> Result<Vec<Target>, Fail> {
    let cwd = if args.here { Some(std::env::current_dir().map_err(|e| (1, format!("Error: skill: {e}")))?) } else { None };
    let target = |agent: &Agent| -> Result<Option<Target>, Fail> {
        Ok(match &cwd {
            Some(cwd) => agent.project.map(|(skills, _)| Target { agent: agent.name, scope: "project", dir: cwd.join(skills).join(NAME) }),
            None => Some(Target { agent: agent.name, scope: "user", dir: resolve(agent.skills.0, agent.skills.1)?.join(NAME) }),
        })
    };
    if let Some(name) = &args.agent {
        let Some(agent) = AGENTS.iter().find(|a| a.name.eq_ignore_ascii_case(name)) else {
            return Err((2, format!("Error: skill: unknown agent: '{name}'\n{}", valid_agents())));
        };
        return match target(agent)? {
            Some(t) => Ok(vec![t]),
            None => Err((1, format!("Error: skill: {} has no known project-level skills directory", agent.name))),
        };
    }
    let mut out = Vec::new();
    for agent in AGENTS {
        let detected = match &cwd {
            Some(cwd) => agent.project.is_some_and(|(_, marker)| cwd.join(marker).is_dir()),
            None => resolve(agent.detect.0, agent.detect.1)?.is_dir(),
        };
        if detected {
            out.extend(target(agent)?);
        }
    }
    if out.is_empty() {
        return Err(if args.here {
            (2, format!("Error: skill: no supported agent directory in the current directory; name one with --agent\n{}", valid_agents()))
        } else {
            (1, format!("Error: skill: no supported agents detected\n{}", valid_agents()))
        });
    }
    Ok(out)
}

fn state(dir: &Path) -> State {
    match fs::symlink_metadata(dir) {
        Err(_) => State::NotInstalled,
        Ok(m) if m.is_dir() && dir.join(MARKER).is_file() => State::Installed,
        Ok(_) => State::Foreign,
    }
}

/// The files `install` writes, relative to the skill directory.
fn bundle() -> Vec<(&'static str, String)> {
    vec![("SKILL.md", TEMPLATE.replace("{{version}}", env!("CARGO_PKG_VERSION"))), (MARKER, String::new())]
}

fn refusal(dir: &Path) -> Fail {
    (
        1,
        format!(
            "Error: skill: refusing to touch {}: no {MARKER} marker present (directory was not created by gram-frame); pass --force to override",
            dir.display()
        ),
    )
}

fn io(e: std::io::Error, dir: &Path) -> Fail {
    (1, format!("Error: skill: {}: {e}", dir.display()))
}

fn clear(dir: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(dir),
        Ok(_) => fs::remove_file(dir),
        Err(_) => Ok(()),
    }
}

fn install(dir: &Path) -> Result<(), Fail> {
    let parent = dir.parent().expect("a skill directory has a parent");
    fs::create_dir_all(parent).map_err(|e| io(e, parent))?;
    let stage = parent.join(format!(".{NAME}.staging-{}", std::process::id()));
    clear(&stage).map_err(|e| io(e, &stage))?;
    fs::create_dir(&stage).map_err(|e| io(e, &stage))?;
    for (file, content) in bundle() {
        fs::write(stage.join(file), content).map_err(|e| io(e, &stage))?;
    }
    clear(dir).map_err(|e| io(e, dir))?;
    fs::rename(&stage, dir).map_err(|e| io(e, dir))
}

/// Differences between an installed copy and the bundle: `missing:`, `differs:` or `extra:` lines.
fn drift(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let want = bundle();
    for (file, content) in &want {
        match fs::read_to_string(dir.join(file)) {
            Ok(have) if &have == content => {}
            Ok(_) => out.push(format!("differs: {file}")),
            Err(_) => out.push(format!("missing: {file}")),
        }
    }
    let known: BTreeSet<_> = want.iter().map(|(f, _)| *f).collect();
    if let Ok(entries) = fs::read_dir(dir) {
        let mut extra: Vec<String> =
            entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !known.contains(n.as_str())).collect();
        extra.sort();
        out.extend(extra.into_iter().map(|n| format!("extra: {n}")));
    }
    out
}

fn line(t: &Target, st: &State) -> String {
    format!("{}: {} ({}: {})", t.agent, st.text(), t.scope, t.dir.display())
}

pub fn run(args: SkillArgs) -> Result<u8, Fail> {
    if args.force && matches!(args.action, Action::List | Action::Check) {
        return Err((2, "Error: unexpected argument to skill: --force".into()));
    }
    let targets = targets(&args)?;
    match args.action {
        Action::List => {
            for t in &targets {
                println!("{}", line(t, &state(&t.dir)));
            }
            Ok(0)
        }
        Action::Check => {
            let mut drifted = false;
            for t in &targets {
                match state(&t.dir) {
                    State::Installed => {
                        let d = drift(&t.dir);
                        if d.is_empty() {
                            println!("{}: up to date ({}: {})", t.agent, t.scope, t.dir.display());
                        } else {
                            drifted = true;
                            println!("{}: drifted ({}: {})", t.agent, t.scope, t.dir.display());
                            for l in d {
                                println!("  {l}");
                            }
                        }
                    }
                    other => println!("{}", line(t, &other)),
                }
            }
            Ok(drifted as u8)
        }
        Action::Install | Action::Remove => {
            // Every target is checked before any is changed, so a refusal leaves the others untouched.
            for t in &targets {
                if matches!(state(&t.dir), State::Foreign) && !args.force {
                    return Err(refusal(&t.dir));
                }
            }
            for t in &targets {
                if args.action == Action::Install {
                    install(&t.dir)?;
                    println!("installed {NAME} skill into {}", t.dir.display());
                } else if matches!(state(&t.dir), State::NotInstalled) {
                    println!("{}", line(t, &State::NotInstalled));
                } else {
                    clear(&t.dir).map_err(|e| io(e, &t.dir))?;
                    println!("removed {NAME} skill from {}", t.dir.display());
                }
            }
            Ok(0)
        }
    }
}
