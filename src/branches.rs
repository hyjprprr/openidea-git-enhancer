//! Feature 1: show a Git branch note after every repository root in the Project tree.

use std::collections::HashMap;

use openidea_plugin::{host, LogLevel};

pub const SET: &str = "git-enhancer.branch-note";

#[derive(Default)]
pub struct BranchState {
    notes: HashMap<String, String>,
}

impl BranchState {
    /// Rescan all open projects and update notes only when a branch changed.
    pub fn refresh(&mut self) {
        let projects = match host::projects() {
            Ok(projects) => projects,
            Err(err) => {
                log("projects()", &err.to_string());
                return;
            }
        };

        for project in projects {
            let roots = match project.vcs_roots() {
                Ok(roots) => roots,
                Err(err) => {
                    log("vcs_roots()", &err.to_string());
                    continue;
                }
            };

            for root in roots {
                let info = match project.vcs_repository_at(&root) {
                    Ok(info) => info,
                    Err(err) => {
                        log("vcs_repository_at(root)", &err.to_string());
                        continue;
                    }
                };
                let Some(info) = info else { continue };

                let branch = info
                    .branch
                    .clone()
                    .unwrap_or_else(|| "detached HEAD".to_owned());
                let note = format!("⎇ {branch}");
                if self.notes.get(&root) == Some(&note) {
                    continue;
                }

                let tooltip = format!(
                    "{}\n{}\n{}",
                    branch,
                    info.commit.unwrap_or_else(|| "no commit".into()),
                    root
                );
                match host::set_file_note(&root, SET, &note, Some(&tooltip)) {
                    Ok(()) => {
                        self.notes.insert(root, note);
                    }
                    Err(err) => log("set_file_note", &err.to_string()),
                }
            }
        }
    }

    pub fn clear(&mut self) {
        let _ = host::clear_file_decorations(SET);
        self.notes.clear();
    }
}

fn log(what: &str, message: &str) {
    host::log(LogLevel::Warn, &format!("git-enhancer branches: {what}: {message}"));
}
