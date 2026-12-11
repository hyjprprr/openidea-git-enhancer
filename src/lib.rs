//! OpenIDEA Git Enhancer: project-tree branch labels and caret-line inline blame.

mod blame;
mod branches;
mod paths;

use openidea_plugin::{
    host, register_plugin, Context, Error, Event, EventKind, Invocation, LogLevel, Plugin,
};

#[derive(Default)]
struct GitEnhancer {
    branches: branches::BranchState,
    blame: blame::BlameState,
}

impl Plugin for GitEnhancer {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        for kind in [
            EventKind::FileOpened,
            EventKind::FileSaved,
            EventKind::VcsChanged,
            EventKind::CaretMoved,
            EventKind::ProjectTreeExpanded,
        ] {
            if let Err(err) = host::subscribe(kind) {
                host::log(
                    LogLevel::Warn,
                    &format!("git-enhancer: subscribe {:?}: {err}", kind),
                );
            }
        }
        self.branches.refresh();
        // Repositories may still be discovered after activation (project indexing).
        // Retry a couple of times so the tree notes appear without opening a file first.
        for (id, delay) in [("branches.refresh.1", 1_200), ("branches.refresh.2", 5_000)] {
            if let Err(err) = host::schedule(id, delay) {
                host::log(
                    LogLevel::Warn,
                    &format!("git-enhancer: schedule {id}: {err}"),
                );
            }
        }
        Ok(())
    }

    fn deactivate(&mut self) {
        self.blame.invalidate_all();
        self.branches.clear();
    }

    fn run_command(
        &mut self,
        id: &str,
        _ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        Err(Error::NotFound(format!("unknown command {id}")))
    }

    fn handle_events(&mut self, events: &[Event], _ctx: &Invocation) {
        for event in events {
            match event {
                Event::VcsChanged(_) => {
                    // A branch may have changed, so force the notes to be rewritten.
                    self.branches.clear();
                    self.branches.refresh();
                    self.blame.invalidate_all();
                }
                Event::FileOpened(_) | Event::Scheduled => self.branches.refresh(),
                Event::FileSaved(path) => self.blame.invalidate_file(path),
                Event::Other { kind, data } if kind == "caret-moved" => {
                    if let Some((path, line, true)) = parse_caret(data) {
                        self.blame.show_at(&path, line);
                    }
                }
                Event::Other { kind, .. } if kind == "project-tree-expanded" => {
                    self.branches.refresh();
                }
                Event::Other { kind, data } if kind == "timer" => {
                    if serde_json::from_str::<String>(data)
                        .is_ok_and(|id| id.starts_with("branches.refresh"))
                    {
                        self.branches.refresh();
                    }
                }
                _ => {}
            }
        }
    }
}

/// `caret-moved` is an additive event: `{path, line, col, settled}`, 0-based UTF-16.
fn parse_caret(data: &str) -> Option<(String, u32, bool)> {
    let value: serde_json::Value = serde_json::from_str(data).ok()?;
    let path = value.get("path")?.as_str()?.to_owned();
    let line = value.get("line")?.as_u64()? as u32;
    let settled = value
        .get("settled")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    Some((path, line, settled))
}

register_plugin!(GitEnhancer);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::{mock::MockHost, ProcessOutput, RepositoryInfo};

    const ALICE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const BOB: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn porcelain(sha: &str, author: &str, final_line: u32) -> String {
        format!(
            "{sha} 1 {final_line} 1\nauthor {author}\nauthor-mail <{author}@example.com>\nauthor-time 1700000000\nauthor-tz +0000\ncommitter {author}\nsummary {author} commit\nfilename A.java\n\tcontent\n"
        )
    }

    /// `saved` is the file on disk (Alice then Bob); `buffer` is the open,
    /// unsaved editor document. Disk and buffer deliberately disagree.
    fn fixture(saved: &str, buffer: &str) -> MockHost {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "vcs.read",
            "events",
            "editor.read",
            "process:git",
        ]);
        mock.set_project_root(Some("/project"));
        mock.add_file("/project/A.java", saved);
        mock.set_vcs_repositories(vec![RepositoryInfo {
            root: "/project".to_owned(),
            // Overwritten by vcs_repository_at with the path relative to the repo.
            relative_path: String::new(),
            branch: Some("main".to_owned()),
            commit: Some(BOB.to_owned()),
            upstream: None,
            ahead: 0,
            remotes: Vec::new(),
        }]);
        mock.open_editor("/project/A.java", "text", buffer, &[]);
        mock
    }

    fn caret(line: u32) -> Event {
        Event::Other {
            kind: "caret-moved".to_owned(),
            data: format!(r#"{{"path":"/project/A.java","line":{line},"col":0,"settled":true}}"#),
        }
    }

    fn attribution(mock: &MockHost) -> String {
        let decorations = mock.markdown_decorations();
        let items = &decorations[&(blame::SET.to_owned(), "/project/A.java".to_owned())];
        assert_eq!(items.len(), 1);
        items[0].after.clone().unwrap()
    }

    #[test]
    fn reads_caret_event() {
        let (path, line, settled) =
            parse_caret(r#"{"path":"D:\\p\\A.java","line":12,"col":3,"settled":true}"#).unwrap();
        assert_eq!(path, "D:\\p\\A.java");
        assert_eq!(line, 12);
        assert!(settled);
    }

    #[test]
    fn ignores_unsettled_and_malformed_events() {
        assert!(parse_caret("not json").is_none());
        let (_, line, settled) =
            parse_caret(r#"{"path":"/p/A.java","line":0,"settled":false}"#).unwrap();
        assert_eq!(line, 0);
        assert!(!settled);
    }

    /// An unsaved insertion at the top shifts every line down. The caret on
    /// buffer line 2 (alice_line) must blame Alice, not the Bob on saved line 2.
    #[test]
    fn unsaved_insertion_blames_the_caret_line() {
        let buffer = "new_line\nalice_line\nbob_line\n";
        let mock = fixture("alice_line\nbob_line\n", buffer);
        mock.on_process("git", move |args, stdin| {
            assert!(
                args.windows(2).any(|pair| pair == ["--contents", "-"]),
                "must blame stdin, not the saved file"
            );
            assert!(args.windows(2).any(|pair| pair == ["-L", "2,2"]));
            assert_eq!(stdin, Some(buffer));
            Ok(ProcessOutput {
                status: Some(0),
                stdout: porcelain(ALICE, "Alice", 2),
                stderr: String::new(),
            })
        });

        GitEnhancer::default().handle_events(&[caret(1)], &mock.invocation());

        assert!(attribution(&mock).contains("Alice"));
        assert_eq!(mock.process_runs().len(), 1);
    }

    /// The mirror case: an unsaved deletion at the top shifts every line up.
    #[test]
    fn unsaved_deletion_blames_the_caret_line() {
        let mock = fixture("alice_line\nbob_line\n", "bob_line\n");
        mock.on_process("git", |args, stdin| {
            assert!(args.windows(2).any(|pair| pair == ["-L", "1,1"]));
            assert_eq!(stdin, Some("bob_line\n"));
            Ok(ProcessOutput {
                status: Some(0),
                stdout: porcelain(BOB, "Bob", 1),
                stderr: String::new(),
            })
        });

        GitEnhancer::default().handle_events(&[caret(0)], &mock.invocation());

        assert!(attribution(&mock).contains("Bob"));
        assert_eq!(mock.process_runs().len(), 1);
    }

    /// (path, HEAD, line) alone is not enough: reopening the document with the
    /// same version number but different text must not reuse a stale blame.
    #[test]
    fn cache_key_tracks_buffer_content() {
        let mock = fixture("alice_line\nbob_line\n", "alice_line\nbob_line\n");
        mock.on_process("git", |args, stdin| {
            let author = if stdin == Some("alice_line\nbob_line\n") {
                "Alice"
            } else {
                "Bob"
            };
            let line = args.windows(2).find(|pair| pair[0] == "-L").unwrap()[1]
                .split(',')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            Ok(ProcessOutput {
                status: Some(0),
                stdout: porcelain(ALICE, author, line),
                stderr: String::new(),
            })
        });

        let mut plugin = GitEnhancer::default();
        plugin.handle_events(&[caret(0)], &mock.invocation());
        assert!(attribution(&mock).contains("Alice"));

        // Same path, same HEAD, same line, same version — but different text.
        mock.open_editor("/project/A.java", "text", "bob_line\nalice_line\n", &[]);
        plugin.handle_events(&[caret(0)], &mock.invocation());
        assert!(attribution(&mock).contains("Bob"));
        assert_eq!(
            mock.process_runs().len(),
            2,
            "the changed buffer must bypass the cache"
        );
    }
}
