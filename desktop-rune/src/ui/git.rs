//! A session's repository: where its branch stands, what is done with it,
//! and its pull request. What to offer when is T3 Code's.

use serde::Deserialize;

use super::*;

/// GET /api/git/status.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Standing {
    pub repo: bool,
    /// "" on a detached HEAD.
    pub branch: String,
    pub base: String,
    pub on_default: bool,
    pub dirty: bool,
    pub remote: String,
    pub published: bool,
    pub ahead: i64,
    pub behind: i64,
    pub over_base: i64,
    pub pr: Option<Pr>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Pr {
    pub number: i64,
    pub state: String,
}

/// GET /api/git/pr.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Pull {
    pub number: i64,
    pub url: String,
    pub title: String,
    pub body: String,
    /// OPEN, MERGED or CLOSED.
    pub state: String,
    pub draft: bool,
    pub branch: String,
    pub base: String,
    pub checks: String,
    pub mergeable: String,
    pub merge_state: String,
    pub review: String,
    pub add: i64,
    pub del: i64,
    pub runs: Vec<Check>,
    pub ways: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Check {
    pub name: String,
    pub state: String,
    pub url: String,
}

impl Pull {
    pub fn open(&self) -> bool {
        self.state == "OPEN"
    }

    /// Why it can't be merged now, "" when it can.
    pub fn held(&self) -> &'static str {
        match () {
            _ if self.mergeable == "CONFLICTING" => "有冲突",
            _ if self.merge_state == "BLOCKED" && self.review == "CHANGES_REQUESTED" => "评审要求修改",
            _ if self.merge_state == "BLOCKED" && self.review == "REVIEW_REQUIRED" => "等待评审",
            _ if self.merge_state == "BLOCKED" && self.checks == "failure" => "检查未通过",
            _ if self.merge_state == "BLOCKED" && self.checks == "pending" => "等待检查",
            _ if self.merge_state == "BLOCKED" => "未满足合并条件",
            _ => "",
        }
    }
}

pub fn way_name(way: &str) -> &'static str {
    match way {
        "merge" => "合并提交",
        "rebase" => "变基合并",
        _ => "压缩合并",
    }
}

/// Something done to the repository, by alma-core's name for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Commit,
    Push,
    Pr,
    CommitPush,
    CommitPushPr,
    Pull,
}

impl Deed {
    fn wire(self) -> &'static str {
        match self {
            Deed::Commit => "commit",
            Deed::Push => "push",
            Deed::Pr => "pr",
            Deed::CommitPush => "commit_push",
            Deed::CommitPushPr => "commit_push_pr",
            Deed::Pull => "pull",
        }
    }

    fn commits(self) -> bool {
        matches!(self, Deed::Commit | Deed::CommitPush | Deed::CommitPushPr)
    }

    /// Whether, on the default branch, it is asked about first.
    fn leaves(self) -> bool {
        !matches!(self, Deed::Commit | Deed::Pull)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Do(Deed),
    SeePr,
    /// Nothing the app can do: the branch and the remote's went apart.
    Apart,
}

impl Standing {
    pub fn pr_open(&self) -> bool {
        self.pr.as_ref().is_some_and(|p| p.state == "OPEN")
    }

    fn can_pr(&self) -> bool {
        !self.branch.is_empty() && !self.remote.is_empty() && !self.on_default && !self.pr_open() && self.behind == 0 && !self.base.is_empty()
    }

    /// The one next step, `None` when there is none.
    pub fn quick(&self) -> Option<Quick> {
        if !self.repo {
            return None;
        }
        let ours = self.pr_open() || !self.can_pr();
        if self.dirty {
            if self.branch.is_empty() {
                return None;
            }
            let deed = match () {
                _ if self.behind > 0 || self.remote.is_empty() => Deed::Commit,
                _ if ours => Deed::CommitPush,
                _ => Deed::CommitPushPr,
            };
            return Some(Quick::Do(deed));
        }
        match () {
            _ if self.branch.is_empty() || self.remote.is_empty() => None,
            _ if self.behind > 0 && self.ahead > 0 => Some(Quick::Apart),
            _ if self.behind > 0 => Some(Quick::Do(Deed::Pull)),
            _ if self.ahead > 0 && ours => Some(Quick::Do(Deed::Push)),
            _ if self.ahead > 0 => Some(Quick::Do(Deed::Pr)),
            _ if self.pr.is_some() => Some(Quick::SeePr),
            _ if self.over_base > 0 && self.can_pr() => Some(Quick::Do(Deed::Pr)),
            _ => None,
        }
    }

    pub fn quick_name(&self, q: Quick) -> String {
        match q {
            Quick::Do(Deed::Commit) => "提交".into(),
            Quick::Do(Deed::Push) => "推送".into(),
            Quick::Do(Deed::CommitPush) => "提交并推送".into(),
            Quick::Do(Deed::CommitPushPr) => "提交并开 PR".into(),
            Quick::Do(Deed::Pr) if self.ahead > 0 => "推送并开 PR".into(),
            Quick::Do(Deed::Pr) => "开 PR".into(),
            Quick::Do(Deed::Pull) => "拉取".into(),
            Quick::SeePr => format!("PR #{}", self.pr.as_ref().map_or(0, |p| p.number)),
            Quick::Apart => "与远端分叉".into(),
        }
    }

    /// The single steps there are now.
    pub fn steps(&self) -> Vec<Step> {
        let mut v = Vec::new();
        if !self.repo {
            return v;
        }
        if self.dirty {
            v.push(Step::Commit);
        }
        if !self.branch.is_empty() && !self.remote.is_empty() && self.behind == 0 && self.ahead > 0 {
            v.push(Step::Push);
        }
        if self.pr.is_some() {
            v.push(Step::SeePr);
        }
        if self.over_base > 0 && self.can_pr() {
            v.push(Step::OpenPr);
        }
        v
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Opens the changes, where the message is written.
    Commit,
    Push,
    OpenPr,
    SeePr,
}

/// What the window holds of the open session's repository.
#[derive(Debug, Default)]
pub struct Git {
    /// The pane `at` is of.
    pane: String,
    pub at: Standing,
    /// The pane something is being done in, and what is under way.
    pub busy: Option<(String, &'static str)>,
    /// Waits for the person to say where: on the default branch, or a new one.
    pub ask: Option<(Deed, &'static str)>,
    pub message: TextEdit,
    /// Changed files left out of the next commit.
    pub skip: BTreeSet<String>,
    /// The next commit goes on a branch of its own.
    pub aside: bool,
    /// The merge button was pressed once.
    pub sure: bool,
    pub way: usize,
    pub branches: Vec<String>,
    pub find: TextEdit,
    /// What the changes panel shows, and what else it could.
    pub span: Span,
    pub spans: Spans,
    /// A comment being written on what is shown.
    pub remark: Option<Remark>,
    /// Where the shown lines are while some are being chosen.
    pub rows: HashMap<usize, [f32; 4]>,
}

impl Git {
    /// `at`, as `pane`'s.
    #[cfg(feature = "dev")]
    pub fn of(pane: &str, at: Standing) -> Git {
        Git { pane: pane.to_owned(), at, ..Git::default() }
    }

    pub fn leave(&mut self) {
        // What is under way goes on, whichever session is open.
        *self = Git { busy: self.busy.take(), ..Git::default() };
    }

    pub fn busy_in(&self, pane: &str) -> Option<&'static str> {
        self.busy.as_ref().filter(|b| b.0 == pane).map(|b| b.1)
    }
}

fn said(e: Failed) -> String {
    match e.code.as_str() {
        "busy" => "这个仓库正在执行另一个 Git 操作",
        "branch_changed" => "分支已切换，请再试一次",
        "detached" => "当前不在任何分支上",
        "no_remote" => "仓库没有远端",
        "behind" => "远端有新提交，先拉取",
        "nothing" => "没有可提交的改动",
        "nothing_new" => "没有可开 PR 的提交",
        "on_default" => "开 PR 需要另一个分支",
        "gh_missing" => "需要先安装 GitHub CLI（gh）",
        "gh_login" => "需要先在终端运行 gh auth login",
        "timeout" => "Git 操作超时",
        _ if e.message.is_empty() => return e.code,
        _ => return e.message,
    }
    .into()
}

impl Ui {
    /// Reads where the branch stands; then once more, after the remote and
    /// GitHub were asked.
    pub(super) fn load_git(&self) {
        self.read_git("");
        self.read_git("&fetch=1");
    }

    fn read_git(&self, how: &'static str) {
        let (Some(l), true) = (&self.link, self.starting.is_none() && self.current().is_some()) else { return };
        let pane = self.sel.clone();
        l.get(format!("/api/git/status?pane={}{how}", enc(&pane)), move |s, r, _| {
            if let (Some(at), true) = (r.ok().and_then(read), s.sel == pane) {
                s.git.pane = pane;
                s.git.at = at;
            }
        });
    }

    /// Where the open session's branch stands, once known.
    pub fn standing(&self) -> Option<&Standing> {
        Some(&self.git.at).filter(|g| g.repo && self.git.pane == self.sel)
    }

    pub fn quick(&mut self, on: &'static str) {
        match self.standing().and_then(Standing::quick) {
            Some(Quick::Do(d)) => self.deed(d, on),
            Some(Quick::SeePr) => self.see_pr(),
            Some(Quick::Apart) | None => {}
        }
    }

    pub fn git_step(&mut self, step: Step) {
        self.menu = None;
        match step {
            Step::Commit => {
                if matches!(self.panel, Some(Panel::Changes { .. })) {
                    self.pick_span(Span::default());
                } else {
                    self.toggle_changes();
                }
            }
            Step::Push => self.deed(Deed::Push, "git-more"),
            Step::OpenPr => self.deed(Deed::Pr, "git-more"),
            Step::SeePr => self.see_pr(),
        }
    }

    /// Does it, asking first where to when it would go to the default
    /// branch. `on` is the button to ask at.
    pub fn deed(&mut self, d: Deed, on: &'static str) {
        let Some(at) = self.standing() else { return };
        let aside = d.commits() && self.git.aside;
        if at.on_default && d.leaves() && !aside {
            self.git.ask = Some((d, on));
            self.menu = Some(Menu::GitWhere);
            return;
        }
        self.do_git(d, aside);
    }

    pub fn deed_where(&mut self, aside: bool) {
        self.menu = None;
        if let Some((d, _)) = self.git.ask.take() {
            self.do_git(d, aside);
        }
    }

    fn do_git(&mut self, d: Deed, aside: bool) {
        let (Some(l), Some(at), None) = (&self.link, self.standing(), &self.git.busy) else { return };
        let mut body = json!({"pane": self.sel, "do": d.wire(), "branch": at.branch, "new_branch": aside});
        if d.commits() {
            body["message"] = self.git.message.text.trim().into();
            if let (Some(Panel::Changes { of: Some(c), .. }), false) = (&self.panel, self.git.skip.is_empty()) {
                body["files"] = c.files.iter().map(|f| f.path.as_str()).filter(|p| !self.git.skip.contains(*p)).collect();
            }
        }
        let pane = self.sel.clone();
        l.run(
            // A commit's hooks and a push may take their time.
            move |port| crate::net::request(port, "POST", "/api/git/run", Some(&body), Duration::from_secs(660)),
            move |s, r, _| {
                s.git.busy = None;
                if s.sel != pane {
                    return;
                }
                let ok = r.is_ok();
                if let Err(e) = r {
                    s.error = said(e);
                } else if d.commits() {
                    s.git.message.clear();
                    s.git.skip.clear();
                    s.git.aside = false;
                }
                s.read_git("&fresh=1");
                match &s.panel {
                    Some(Panel::Changes { .. }) => {
                        s.load_changes();
                        s.load_spans();
                    }
                    Some(Panel::Pull(_)) => s.load_pull(),
                    _ => {}
                }
                if ok && matches!(d, Deed::Pr | Deed::CommitPushPr) {
                    s.see_pr();
                }
            },
        );
        self.error.clear();
        let first = if d.commits() { "writing" } else { d.wire() };
        self.git.busy = Some((self.sel.clone(), step_name(first)));
    }

    /// {type: "git_step", at: {pane, step}}.
    pub(super) fn git_stepped(&mut self, v: &Value) -> bool {
        let at = |k: &str| v.pointer(k).and_then(Value::as_str).unwrap_or_default();
        match &mut self.git.busy {
            Some((pane, now)) if pane == at("/at/pane") => {
                *now = step_name(at("/at/step"));
                true
            }
            _ => false,
        }
    }

    pub fn toggle_skip(&mut self, path: &str) {
        if !self.git.skip.remove(path) {
            self.git.skip.insert(path.to_owned());
        }
    }

    // The pull request.

    pub fn see_pr(&mut self) {
        self.menu = None;
        self.git.sure = false;
        self.panel = Some(Panel::Pull(None));
        self.load_pull();
    }

    fn load_pull(&self) {
        self.load_pull_after(Duration::ZERO);
    }

    fn load_pull_after(&self, wait: Duration) {
        let Some(l) = &self.link else { return };
        let pane = self.sel.clone();
        l.get_after(wait, format!("/api/git/pr?pane={}", enc(&pane)), move |s, r, _| {
            if s.sel != pane {
                return;
            }
            let Some(Panel::Pull(of)) = &mut s.panel else { return };
            match r {
                Ok(v) => {
                    let p: Pull = read(v).unwrap_or_default();
                    // GitHub works out whether it merges only once asked.
                    let more = p.open() && (p.checks == "pending" || p.mergeable == "UNKNOWN");
                    *of = Some(p);
                    if more {
                        s.look_again();
                    }
                }
                Err(e) if e.code == "no_pr" => s.panel = None,
                Err(e) => s.error = said(e),
            }
        });
    }

    fn look_again(&self) {
        let Some(l) = &self.link else { return };
        let pane = self.sel.clone();
        l.run(
            |_| std::thread::sleep(Duration::from_secs(20)),
            move |s, (), _| {
                if s.sel == pane && matches!(s.panel, Some(Panel::Pull(_))) {
                    s.load_pull();
                }
            },
        );
    }

    /// Merges on the second press: it can't be taken back.
    pub fn merge(&mut self) {
        if !std::mem::replace(&mut self.git.sure, true) {
            return;
        }
        self.git.sure = false;
        let (Some(l), Some(Panel::Pull(Some(p))), None) = (&self.link, &self.panel, &self.git.busy) else { return };
        let way = p.ways.get(self.git.way).cloned().unwrap_or_default();
        let pane = self.sel.clone();
        l.post("/api/herdr/pr/merge", json!({"pane": pane, "number": p.number, "method": way}), move |s, r, _| {
            s.git.busy = None;
            if s.sel != pane {
                return;
            }
            match r {
                Ok(v) if v.get("ok").and_then(Value::as_bool) == Some(true) => {}
                Ok(v) => s.error = v.get("error").and_then(Value::as_str).unwrap_or("合并失败").to_owned(),
                Err(e) => s.error = said(e),
            }
            s.load_pull();
            s.read_git("&fresh=1");
        });
        self.error.clear();
        self.git.busy = Some((self.sel.clone(), "合并中"));
    }

    pub fn pr_ready(&mut self) {
        let (Some(l), None) = (&self.link, &self.git.busy) else { return };
        let pane = self.sel.clone();
        l.post("/api/git/pr/ready", json!({"pane": pane}), move |s, r, _| {
            s.git.busy = None;
            if s.sel != pane {
                return;
            }
            if let Err(e) = r {
                s.error = said(e);
            }
            s.load_pull();
        });
        self.git.busy = Some((self.sel.clone(), "更新中"));
    }

    // Where a new session works.

    /// Whether a new session gets a worktree of its own: what was picked, or
    /// else the project's own setting. `None` outside a repository.
    pub fn apart(&self) -> Option<bool> {
        let w = self.workspace(&self.fresh.workspace).filter(|w| w.git_repo)?;
        Some(self.fresh.apart.as_ref().filter(|p| p.0 == w.workspace_id).map_or(w.worktree_setting.on, |p| p.1))
    }

    /// The branch a new worktree starts from, "" for the project's default.
    pub fn start_from(&self) -> &str {
        let kept = self.workspace(&self.fresh.workspace).map_or("", |w| w.worktree_setting.base.as_str());
        self.picked_from().unwrap_or(kept)
    }

    fn picked_from(&self) -> Option<&str> {
        self.fresh.from.as_ref().filter(|p| p.0 == self.fresh.workspace).map(|p| p.1.as_str())
    }

    pub(super) fn place_in(&self, body: &mut Value) {
        if self.apart() == Some(true) {
            body["worktree"] = true.into();
            if self.picked_from().is_some() {
                body["base"] = self.start_from().into();
            }
        }
    }

    pub fn pick_apart(&mut self, apart: bool) {
        self.menu = None;
        self.fresh.apart = Some((self.fresh.workspace.clone(), apart));
    }

    pub fn pick_from(&mut self, branch: &str) {
        self.menu = None;
        self.fresh.from = Some((self.fresh.workspace.clone(), branch.to_owned()));
    }

    pub fn branch_menu(&mut self, tx: &mut Tx) {
        if self.menu == Some(Menu::From) {
            self.menu = None;
            return;
        }
        self.menu = Some(Menu::From);
        self.git.find.clear();
        self.git.branches.clear();
        tx.focus_when_shown("find-branch", false);
        let Some(l) = &self.link else { return };
        let of = self.fresh.workspace.clone();
        l.get(format!("/api/git/branches?workspace={}", enc(&of)), move |s, r, _| {
            if s.fresh.workspace != of {
                return;
            }
            match r {
                Ok(v) => s.git.branches = read_list(v.get("branches")),
                Err(e) => s.error = said(e),
            }
        });
    }
}

fn step_name(step: &str) -> &'static str {
    match step {
        "writing" => "生成说明",
        "commit" => "提交中",
        "push" => "推送中",
        "pr" => "开 PR 中",
        "pull" => "拉取中",
        _ => "处理中",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(f: impl FnOnce(&mut Standing)) -> Standing {
        let mut s = Standing { repo: true, branch: "fix".into(), base: "main".into(), remote: "origin".into(), published: true, ..Standing::default() };
        f(&mut s);
        s
    }

    fn pr(s: &mut Standing, state: &str) {
        s.pr = Some(Pr { number: 7, state: state.into() });
    }

    #[test]
    fn the_next_step_is_t3s() {
        let q = |f: fn(&mut Standing)| {
            let s = at(f);
            s.quick().map(|q| s.quick_name(q)).unwrap_or_default()
        };
        assert_eq!(q(|_| {}), "");
        assert_eq!(q(|s| s.repo = false), "");
        assert_eq!(q(|s| s.dirty = true), "提交并开 PR");
        assert_eq!(q(|s| (s.dirty, s.on_default) = (true, true)), "提交并推送");
        assert_eq!(q(|s| (s.dirty, s.behind) = (true, 1)), "提交");
        assert_eq!(q(|s| (s.dirty, s.remote) = (true, String::new())), "提交");
        assert_eq!(q(|s| {
            s.dirty = true;
            pr(s, "OPEN");
        }), "提交并推送");
        assert_eq!(q(|s| (s.ahead, s.over_base) = (1, 1)), "推送并开 PR");
        assert_eq!(q(|s| (s.ahead, s.on_default) = (1, true)), "推送");
        assert_eq!(q(|s| s.behind = 2), "拉取");
        assert_eq!(q(|s| (s.ahead, s.behind) = (1, 1)), "与远端分叉");
        assert_eq!(q(|s| s.over_base = 1), "开 PR");
        assert_eq!(q(|s| {
            s.over_base = 1;
            pr(s, "OPEN");
        }), "PR #7");
        assert_eq!(q(|s| pr(s, "MERGED")), "PR #7");
    }

    #[test]
    fn pushing_the_default_branch_is_asked_about() {
        let mut u = Ui { sel: "p".into(), ..Ui::default() };
        u.git.pane = "p".into();
        u.git.at = at(|s| (s.dirty, s.on_default) = (true, true));
        u.deed(Deed::CommitPush, "git");
        assert_eq!((u.menu, u.git.ask), (Some(Menu::GitWhere), Some((Deed::CommitPush, "git"))));
        u.menu = None;
        u.git.ask = None;
        u.git.aside = true;
        u.deed(Deed::CommitPush, "git");
        assert_eq!(u.menu, None);
    }

    #[test]
    fn a_new_session_goes_where_the_project_says_until_picked() {
        let mut u = Ui::default();
        u.snap.workspaces = read_list(Some(&json!([{"workspace_id": "w", "git_repo": true, "worktree_setting": {"on": true, "base": "dev"}}])));
        u.fresh.workspace = "w".into();
        let body = |u: &Ui| {
            let mut b = json!({});
            u.place_in(&mut b);
            b
        };
        assert_eq!((body(&u), u.start_from()), (json!({"worktree": true}), "dev"));
        u.pick_from("main");
        assert_eq!(body(&u), json!({"worktree": true, "base": "main"}));
        u.pick_apart(false);
        assert_eq!(body(&u), json!({}));
        // Another project has its own.
        u.snap.workspaces.push(Workspace { workspace_id: "x".into(), git_repo: true, ..Workspace::default() });
        u.fresh.workspace = "x".into();
        u.pick_apart(true);
        assert_eq!(body(&u), json!({"worktree": true}));
    }
}
