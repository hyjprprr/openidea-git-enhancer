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
        ] {
            if let Err(err) = host::subscribe(kind) {
                host::log(
                    LogLevel::Warn,
                    &format!("git-enhancer: subscribe {:?}: {err}", kind),
                );
            }
        }
        self.branches.refresh();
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
                Event::FileOpened(_) => self.branches.refresh(),
                Event::FileSaved(path) => self.blame.invalidate_file(path),
                Event::Other { kind, data } if kind == "caret-moved" => {
                    if let Some((path, line, true)) = parse_caret(data) {
                        self.blame.show_at(&path, line);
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
    use super::parse_caret;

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
}
