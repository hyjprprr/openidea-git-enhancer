//! Feature 2: inline blame label on the caret line.
//!
//! The IDE's `vcs.blame` host call resolves the repository from the *project root*.
//! In a multi-repo workspace whose root is not itself a Git repository it returns
//! an empty list for every file, so we run `git blame` in the file's own repository
//! through the plugin's `process:git` capability instead.

use std::collections::HashMap;

use openidea_plugin::{
    host, BlameLine, LogLevel, MarkdownDecoration, Position, Project, Range, RepositoryInfo,
};

use crate::paths;

pub const SET: &str = "git-enhancer.blame";

#[derive(Default)]
pub struct BlameState {
    cache: HashMap<(String, String, u32), BlameLine>,
}

impl BlameState {
    pub fn invalidate_all(&mut self) {
        self.cache.clear();
        if let Err(err) = host::clear_decorations(SET) {
            log("clear_decorations", &err.to_string());
        }
    }

    pub fn invalidate_file(&mut self, path: &str) {
        let path = paths::normalize(path);
        self.cache.retain(|(cached, _, _), _| cached != &path);
    }

    /// Show attribution for `line` (0-based) as text after the line.
    pub fn show_at(&mut self, path: &str, line: u32) {
        let Some(project) = host::project_of(path) else { return };
        let repo: Option<RepositoryInfo> = match project.vcs_repository_at(path) {
            Ok(repo) => repo,
            Err(err) => {
                log("vcs_repository_at", &err.to_string());
                return;
            }
        };
        let Some(repo) = repo else { return };

        let root = match project.root() {
            Ok(root) => root,
            Err(err) => {
                log("project.root", &err.to_string());
                return;
            }
        };
        let project_relative = paths::relative_to(&root, path).unwrap_or_else(|| path.to_owned());
        let commit = repo.commit.clone().unwrap_or_default();
        let cache_key = (paths::normalize(path), commit, line);

        let blame = if let Some(blame) = self.cache.get(&cache_key) {
            blame.clone()
        } else {
            match git_blame(&project, &repo, &repo.relative_path, line) {
                Ok(blame) => {
                    self.cache.insert(cache_key, blame.clone());
                    blame
                }
                Err(err) => {
                    log("git blame", &err);
                    return;
                }
            }
        };

        let end = project
            .document(&project_relative)
            .map(|doc| paths::line_utf16_len(&doc.text, line))
            .unwrap_or(0);
        let (start, stop) = if end > 0 { (end - 1, end) } else { (0, 1) };
        let date = paths::format_date(blame.date);
        let short_commit = blame.commit.chars().take(8).collect::<String>();
        let decoration = MarkdownDecoration {
            range: Range::new(Position::new(line, start), Position::new(line, stop)),
            style: "muted".to_owned(),
            hover: Some(format!("{} · {}\n{}", blame.author, date, blame.summary)),
            after: Some(format!(
                " — {} · {} · {}",
                blame.author,
                date,
                paths::truncate(&blame.summary, 72)
            )),
            markdown_hover: Some(format!(
                "**{}** · {}\n\n`{}`  \n{}",
                blame.author, date, short_commit, blame.summary
            )),
        };

        if let Err(err) = host::set_markdown_decorations(path, SET, &[decoration]) {
            log("set_markdown_decorations", &err.to_string());
        }
    }
}

/// Run `git blame` in the file's own repository and parse one porcelain group.
fn git_blame(
    project: &Project,
    repo: &RepositoryInfo,
    project_relative: &str,
    line: u32,
) -> Result<BlameLine, String> {
    let number = (line + 1).to_string();
    let args = vec![
        "-C".to_owned(),
        repo.root.clone(),
        "blame".to_owned(),
        "--line-porcelain".to_owned(),
        "-L".to_owned(),
        format!("{number},{number}"),
        "--".to_owned(),
        project_relative.to_owned(),
    ];
    let output = project
        .run_process("git", &args, None)
        .map_err(|err| err.to_string())?;
    if output.status != Some(0) {
        return Err(format!(
            "git blame failed ({}): {}",
            output.status.unwrap_or(-1),
            paths::truncate(output.stderr.trim(), 200)
        ));
    }

    let mut commit = String::new();
    let mut author = String::new();
    let mut date = 0i64;
    let mut summary = String::new();
    for text in output.stdout.lines() {
        if commit.is_empty() {
            let mut parts = text.split_whitespace();
            if let (Some(sha), Some(_orig), Some(final_line)) =
                (parts.next(), parts.next(), parts.next())
            {
                if sha.len() >= 40
                    && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
                    && final_line == number
                {
                    commit = sha.to_owned();
                }
            }
            continue;
        }
        if let Some(value) = text.strip_prefix("author ") {
            author = value.to_owned();
        } else if let Some(value) = text.strip_prefix("author-time ") {
            date = value.parse().unwrap_or(0);
        } else if let Some(value) = text.strip_prefix("summary ") {
            summary = value.to_owned();
        }
    }
    if commit.is_empty() {
        return Err(format!("unexpected git blame output: {}", paths::truncate(output.stdout.trim(), 200)));
    }
    Ok(BlameLine {
        line,
        commit,
        author,
        date,
        summary,
    })
}

fn log(what: &str, message: &str) {
    host::log(LogLevel::Warn, &format!("git-enhancer blame: {what}: {message}"));
}
