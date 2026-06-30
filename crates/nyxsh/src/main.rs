//! `nyxsh` — a tiny Nyx OS shell that ties the building blocks together:
//! `nyx-shell` parses the command line, `nyx-vfs` is the (capability-scoped)
//! filesystem, and `nyx-env` holds environment variables. It runs a short demo
//! script and prints a transcript.
//!
//!   cargo run -p nyxsh

use nyx_core::Capability;
use nyx_env::Env;
use nyx_shell::{parse, RedirectKind};
use nyx_vfs::Vfs;

struct Shell {
    vfs: Vfs,
    caps: Vec<Capability>,
    env: Env,
    cwd: String,
}

impl Shell {
    fn new() -> Self {
        let mut env = Env::new();
        env.set("HOSTNAME", "nyx");
        env.set("USER", "huzaifa");
        env.set("HOME", "/home/aria");
        env.set("PATH", "/bin:/usr/bin");
        Shell {
            vfs: Vfs::new(),
            caps: vec![Vfs::root_capability()],
            env,
            cwd: "/".to_string(),
        }
    }

    fn resolve(&self, path: &str) -> String {
        let joined = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("{}/{}", self.cwd, path)
        };
        nyx_vfs::normalize(&joined).unwrap_or(joined)
    }

    /// Run one input line (which may contain several `;`-separated pipelines).
    fn run_line(&mut self, line: &str) {
        let pipelines = match parse(line) {
            Ok(p) => p,
            Err(e) => {
                println!("nyxsh: parse error: {e}");
                return;
            }
        };
        for pl in pipelines {
            let mut stdin = String::new();
            let n = pl.commands.len();
            for (i, cmd) in pl.commands.iter().enumerate() {
                if cmd.argv.is_empty() {
                    continue;
                }
                // Input redirect overrides piped stdin.
                for r in &cmd.redirects {
                    if r.kind == RedirectKind::In {
                        match self.vfs.read_to_string(&self.caps, &self.resolve(&r.target)) {
                            Ok(s) => stdin = s,
                            Err(e) => {
                                println!("nyxsh: {}: {e}", r.target);
                                return;
                            }
                        }
                    }
                }
                let result = self.run_builtin(&cmd.argv, &stdin);
                let stdout = match result {
                    Ok(o) => o,
                    Err(e) => {
                        println!("nyxsh: {e}");
                        return;
                    }
                };
                // Output redirect captures stdout to the VFS.
                let mut redirected = false;
                for r in &cmd.redirects {
                    if matches!(r.kind, RedirectKind::Out | RedirectKind::Append) {
                        let path = self.resolve(&r.target);
                        let mut content = stdout.clone();
                        if r.kind == RedirectKind::Append {
                            let prev = self.vfs.read_to_string(&self.caps, &path).unwrap_or_default();
                            content = prev + &content;
                        }
                        if let Err(e) = self.vfs.write(&self.caps, &path, content.into_bytes()) {
                            println!("nyxsh: {}: {e}", r.target);
                            return;
                        }
                        redirected = true;
                    }
                }
                stdin = if redirected { String::new() } else { stdout };
                if i == n - 1 && !redirected && !stdin.is_empty() {
                    print!("{stdin}");
                    if !stdin.ends_with('\n') {
                        println!();
                    }
                }
            }
        }
    }

    fn run_builtin(&mut self, argv: &[String], stdin: &str) -> Result<String, String> {
        let cmd = argv[0].as_str();
        let args: Vec<String> = argv[1..].iter().map(|a| self.env.expand(a)).collect();
        match cmd {
            "echo" => Ok(args.join(" ") + "\n"),
            "pwd" => Ok(format!("{}\n", self.cwd)),
            "help" => Ok("builtins: echo pwd cd ls cat mkdir set env grep help\n".into()),
            "cd" => {
                let dir = self.resolve(args.first().map(String::as_str).unwrap_or("/"));
                self.vfs.list(&self.caps, &dir).map_err(|e| e.to_string())?;
                self.cwd = dir;
                Ok(String::new())
            }
            "ls" => {
                let dir = args.first().map(|a| self.resolve(a)).unwrap_or_else(|| self.cwd.clone());
                let entries = self.vfs.list(&self.caps, &dir).map_err(|e| e.to_string())?;
                Ok(if entries.is_empty() { String::new() } else { entries.join("\n") + "\n" })
            }
            "cat" => {
                if args.is_empty() {
                    return Ok(stdin.to_string());
                }
                let mut out = String::new();
                for a in &args {
                    out.push_str(&self.vfs.read_to_string(&self.caps, &self.resolve(a)).map_err(|e| e.to_string())?);
                }
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
                Ok(out)
            }
            "mkdir" => {
                for a in &args {
                    self.vfs.mkdir(&self.caps, &self.resolve(a)).map_err(|e| e.to_string())?;
                }
                Ok(String::new())
            }
            "set" => {
                for a in &args {
                    if let Some((k, v)) = a.split_once('=') {
                        self.env.set(k, v);
                    }
                }
                Ok(String::new())
            }
            "env" => {
                let mut lines: Vec<String> = self.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
                lines.sort();
                Ok(lines.join("\n") + "\n")
            }
            "grep" => {
                let pat = args.first().cloned().unwrap_or_default();
                let kept: Vec<&str> = stdin.lines().filter(|l| l.contains(&pat)).collect();
                Ok(if kept.is_empty() { String::new() } else { kept.join("\n") + "\n" })
            }
            other => Err(format!("command not found: {other}")),
        }
    }
}

fn main() {
    let script = [
        "mkdir /home",
        "mkdir /home/aria",
        "echo Hello from Nyx OS > /home/aria/greeting.txt",
        "set NAME=Aria",
        "echo Hi $NAME, you are $USER@$HOSTNAME",
        "cat /home/aria/greeting.txt",
        "cat /home/aria/greeting.txt | grep Nyx",
        "ls /home/aria",
        "cd /home/aria",
        "pwd",
        "echo line two >> greeting.txt",
        "cat greeting.txt",
        "env",
    ];

    println!("\n  nyxsh — a Nyx OS shell demo (nyx-shell + nyx-vfs + nyx-env)\n");
    let mut sh = Shell::new();
    for line in script {
        println!("\x1b[1m❯ {line}\x1b[0m");
        sh.run_line(line);
    }
    println!();
}
