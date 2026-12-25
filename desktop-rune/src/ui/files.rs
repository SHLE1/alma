//! The changes and files panels.

use super::*;

impl Ui {
    pub fn toggle_changes(&mut self) {
        if matches!(self.panel, Some(Panel::Changes { .. })) {
            self.panel = None;
            return;
        }
        self.panel = Some(Panel::Changes { of: None, open: None });
        self.git.span = Span::default();
        self.git.remark = None;
        self.load_changes();
        self.load_spans();
        self.load_git();
    }

    pub(super) fn load_changes(&self) {
        let Some(l) = &self.link else { return };
        let (pane, span) = (self.sel.clone(), self.git.span.of.clone());
        l.get(format!("/api/git/changes?pane={}&of={}", enc(&pane), enc(&span)), move |s, r, _| {
            if let (true, Some(Panel::Changes { of, .. })) = (s.sel == pane && s.git.span.of == span, &mut s.panel) {
                let new: Changes = r.ok().and_then(read).unwrap_or_default();
                s.git.skip.retain(|p| new.files.iter().any(|f| f.path == *p));
                *of = Some(new);
            }
        });
    }

    /// The agent started or stopped: what it changed may be another.
    pub(super) fn see_again(&mut self) {
        let Some(Panel::Changes { open, .. }) = &self.panel else { return };
        let path = open.as_ref().map(|o| o.0.clone());
        self.load_changes();
        self.load_spans();
        // The lines under a comment stay what they were.
        if let Some(p) = path.filter(|p| !commented(&self.git, p)) {
            self.load_diff(&p);
        }
    }

    pub fn open_diff(&mut self, path: &str) {
        let Some(Panel::Changes { open, .. }) = &mut self.panel else { return };
        if open.as_ref().is_some_and(|o| o.0 == path) {
            *open = None;
            return;
        }
        *open = Some((path.to_owned(), Diff::default()));
        self.load_diff(path);
    }

    fn load_diff(&self, path: &str) {
        let Some(l) = &self.link else { return };
        let (pane, span, want) = (self.sel.clone(), self.git.span.of.clone(), path.to_owned());
        l.get(format!("/api/git/diff?pane={}&path={}&of={}", enc(&pane), enc(path), enc(&span)), move |s, r, _| {
            if s.sel != pane || s.git.span.of != span || commented(&s.git, &want) {
                return;
            }
            if let Some(Panel::Changes { open: Some((p, d)), .. }) = &mut s.panel
                && *p == want
            {
                let v = r.unwrap_or_default();
                d.lines = Some(hunks(v.get("diff").and_then(Value::as_str).unwrap_or_default()));
                d.truncated = v.get("truncated").and_then(Value::as_bool).unwrap_or(false);
            }
        });
    }

    pub fn toggle_files(&mut self) {
        if matches!(self.panel, Some(Panel::Files { .. })) {
            self.panel = None;
            return;
        }
        self.panel = Some(Panel::Files { dirs: HashMap::new(), open: BTreeSet::new(), file: None });
        self.load_dir("");
    }

    pub fn toggle_dir(&mut self, path: &str) {
        let Some(Panel::Files { dirs, open, .. }) = &mut self.panel else { return };
        if open.remove(path) {
            return;
        }
        open.insert(path.to_owned());
        if !dirs.contains_key(path) {
            self.load_dir(path);
        }
    }

    pub(super) fn load_dir(&self, dir: &str) {
        let Some(l) = &self.link else { return };
        let want = dir.to_owned();
        l.get(format!("/api/herdr/files?pane={}&dir={}", enc(&self.sel), enc(dir)), move |s, r, _| {
            let (Some(Panel::Files { dirs, .. }), Ok(v)) = (&mut s.panel, r) else { return };
            dirs.insert(want, nodes(v.get("files")));
        });
    }

    pub fn open_file(&mut self, path: Option<&str>) {
        let Some(Panel::Files { file, .. }) = &mut self.panel else { return };
        let Some(path) = path else {
            *file = None;
            return;
        };
        *file = Some((path.to_owned(), None));
        let Some(l) = &self.link else { return };
        let want = path.to_owned();
        l.get(format!("/api/herdr/files/content?pane={}&path={}", enc(&self.sel), enc(path)), move |s, r, _| {
            if let Some(Panel::Files { file: Some((p, t)), .. }) = &mut s.panel
                && *p == want
            {
                let text = r.ok().and_then(|v| v.get("content").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default();
                *t = Some(FileText { colours: crate::code::colours(&want, &text), lines: text.lines().map(str::to_owned).collect() });
            }
        });
    }
}

fn nodes(v: Option<&Value>) -> Vec<Node> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|n| {
            let s = |k: &str| n.get(k).and_then(Value::as_str);
            let path = s("path")?;
            let dir = n.get("isDirectory").and_then(Value::as_bool).unwrap_or(false)
                || matches!(s("type"), Some("directory" | "folder"))
                || n.get("children").is_some_and(Value::is_array);
            Some(Node { name: s("name").unwrap_or_else(|| base(path)).to_owned(), path: path.to_owned(), dir })
        })
        .collect()
}

/// Whether a comment is being written on the diff shown of `path`.
fn commented(g: &Git, path: &str) -> bool {
    g.remark.as_ref().is_some_and(|r| r.on(path, false))
}

/// A diff from its first hunk on: the panel names the file already.
pub(super) fn hunks(diff: &str) -> Vec<String> {
    diff.lines().skip_while(|l| !l.starts_with("@@")).map(str::to_owned).collect()
}
