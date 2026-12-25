//! A session's repository: the header's button, the commit box under the
//! changes, the pull request, and where a new session works.

use rune::{Align, El, ScrollSpec, Side, TextEdit, Tx, col, el, icon, row, text, text_input};
use rune_kit_core::Markdown;

use super::{Pad, TextStyleExt, button, item, menu, toggle_menu, tool};
use crate::icons;
use crate::theme::*;
use crate::ui::{Check, Deed, Menu, Pull, Quick, Step, Ui, way_name};

/// The next step and, beside it, the others there are.
pub fn bar(s: &Ui, t: &'static Theme) -> Option<El> {
    let at = s.standing()?;
    let busy = s.git.busy_in(&s.sel);
    let steps = at.steps();
    let quick = at.quick();
    if busy.is_none() && quick.is_none() && steps.is_empty() {
        return None;
    }
    // Beside a panel there is no room for words.
    if s.panel.is_some() && busy.is_none() && !steps.is_empty() {
        return Some(tool(t, "git-more", &icons::COMMIT, "Git", s.menu == Some(Menu::Git)).on_press(|s: &mut Ui| toggle_menu(s, Menu::Git)));
    }
    let name = busy.map(str::to_owned).or_else(|| quick.map(|q| at.quick_name(q)));
    let off = busy.is_some() || quick == Some(Quick::Apart);
    let mut both = super::raised(t, row(), 8.0).h(28.0).mr(4.0).no_window_drag();
    if let Some(name) = name {
        let b = row().key("git").h_full().px(10.0).center_y().radius(8.0).child(text(name).font(TextStyleExt::medium(13.0)).color(if off { t.mute } else { t.fg }));
        both = both.child(if off { b } else { b.hover(t.hover).press(t.hover).on_press(|s: &mut Ui| s.quick("git")) });
    }
    let only = matches!((quick, steps.as_slice()), (Some(Quick::SeePr), [Step::SeePr]) | (Some(Quick::Do(Deed::Push)), [Step::Push]) | (Some(Quick::Do(Deed::Pr)), [Step::OpenPr]));
    if busy.is_none() && !steps.is_empty() && !only {
        both = both.child(
            row().key("git-more").h_full().px(6.0).center_y().radius(8.0).hover(t.hover).press(t.hover).label("Git").child(icon(&icons::DOWN, 12.0).color(t.mute)).on_press(|s: &mut Ui| toggle_menu(s, Menu::Git)),
        );
    }
    Some(both)
}

/// The menus of `bar` and of the panels.
pub fn menus(s: &Ui, t: &'static Theme) -> Option<El> {
    match s.menu? {
        Menu::Span => super::remark::spans(s, t),
        Menu::Git => {
            let steps = s.standing()?.steps();
            Some(menu(t, "git-more", Side::Bottom, Align::End, 150.0).children(steps.into_iter().map(|step| {
                let (key, i, name) = match step {
                    Step::Commit => ("step-commit", &icons::COMMIT, "提交".to_owned()),
                    Step::Push => ("step-push", &icons::UP, "推送".to_owned()),
                    Step::OpenPr => ("step-pr", &icons::PULL, "开 PR".to_owned()),
                    Step::SeePr => ("step-see", &icons::PULL, format!("PR #{}", s.git.at.pr.as_ref().map_or(0, |p| p.number))),
                };
                item(t, key, i, &name, false).on_press(move |s: &mut Ui| s.git_step(step))
            })))
        }
        Menu::GitWhere => {
            let (deed, on) = s.git.ask?;
            let m = menu(t, on, if on == "commit-push" { Side::Top } else { Side::Bottom }, Align::End, 190.0);
            // A pull request has to come from another branch.
            let here = deed != Deed::Pr && deed != Deed::CommitPushPr;
            let m = m.children(here.then(|| item(t, "where-here", &icons::UP, &format!("推送到 {}", s.git.at.branch), false).on_press(|s: &mut Ui| s.deed_where(false))));
            Some(m.child(item(t, "where-new", &icons::BRANCH, "推送到新分支", false).on_press(|s: &mut Ui| s.deed_where(true))))
        }
        Menu::Way => {
            let Some(crate::ui::Panel::Pull(Some(p))) = &s.panel else { return None };
            Some(menu(t, "way", Side::Top, Align::End, 150.0).children(p.ways.iter().enumerate().map(|(i, w)| {
                item(t, format!("way-{w}"), &icons::MERGE, way_name(w), i == s.git.way).on_press(move |s: &mut Ui| {
                    s.menu = None;
                    s.git.way = i;
                    s.git.sure = false;
                })
            })))
        }
        _ => None,
    }
}

/// Whether a changed file goes in the next commit.
pub fn tick(t: &'static Theme, path: &str, on: bool) -> El {
    let p = path.to_owned();
    let b = row().size(16.0, 16.0).center().radius(4.0);
    let b = if on { b.radius(5.0).fill(t.accent).child(icon(&icons::CHECK, 12.0).color(t.on_accent)) } else { b.radius(5.0).border(1.0, t.edge) };
    row().key("tick").size(28.0, 32.0).center().radius(6.0).role("checkbox").label("包含在提交里").child(b).on_press(move |s: &mut Ui| s.toggle_skip(&p))
}

fn field(t: &'static Theme, edit: &TextEdit, key: &'static str, hint: &'static str) -> El {
    text_input(edit, BODY.lh(20.0)).key(key).w_full().min_h(20.0).max_h(120.0).color(t.fg).caret(t.fg, t.select).label(hint).placeholder(hint, t.mute)
}

/// Under the changes: the message, and the commit.
pub fn commit_box(s: &Ui, t: &'static Theme, files: usize) -> Option<El> {
    let at = s.standing().filter(|a| files > 0 && (a.dirty || s.git.busy_in(&s.sel).is_some()))?;
    let busy = s.git.busy_in(&s.sel);
    let off = busy.is_some() || s.git.skip.len() >= files;
    let place = if s.git.aside { "新分支" } else if at.branch.is_empty() { "游离状态" } else { at.branch.as_str() };
    let mut foot = row().w_full().gap(8.0).center_y().child(
        row()
            .key("aside")
            .h(28.0)
            .px(6.0)
            .gap(6.0)
            .center_y()
            .shrink()
            .radius(6.0)
            .hover(t.hover)
            .help("提交到新分支")
            .child(icon(&icons::BRANCH, 14.0).color(t.sub))
            .child(text(place).font(SMALL).color(t.sub).shrink().truncate())
            .on_press(|s: &mut Ui| s.git.aside = !s.git.aside),
    );
    foot = foot.child(el().grow(1.0));
    if let Some(now) = busy {
        foot = foot.child(row().h(32.0).px(6.0).center_y().child(text(now).font(SMALL).color(t.mute)));
    } else {
        let go = !at.remote.is_empty() && at.behind == 0 && (s.git.aside || !at.branch.is_empty());
        foot = foot.child(button(t, "commit", "提交", !go).disabled(off).on_press(|s: &mut Ui| s.deed(Deed::Commit, "commit")));
        if go {
            // On a branch of its own already, or one that is about to be.
            let deed = if (s.git.aside || !at.on_default) && !at.pr_open() { Deed::CommitPushPr } else { Deed::CommitPush };
            let name = at.quick_name(Quick::Do(deed));
            foot = foot.child(button(t, "commit-push", &name, true).disabled(off).on_press(move |s: &mut Ui| s.deed(deed, "commit-push")));
        }
    }
    Some(
        col()
            .key("commit-box")
            .w_full()
            .mt(8.0)
            .p2(12.0, 11.0)
            .gap(12.0)
            .radius(14.0)
            .continuous_corners()
            .fill(t.card)
            .border_gradient(1.0, t.edge, t.line)
            .child(field(t, &s.git.message, "message", "提交说明，留空自动生成").on_edit(|s: &mut Ui| &mut s.git.message))
            .child(foot),
    )
}

/// The pull request of the session's branch.
pub fn pull(s: &Ui, t: &'static Theme, p: Option<&Pull>) -> El {
    let Some(p) = p else { return col().w_full().grow(1.0) };
    let mut top = row().w_full().gap(8.0).center_y().child(text(format!("{} ← {}", p.base, p.branch)).font(SMALL).color(t.mute).shrink().truncate()).child(el().grow(1.0));
    top = top.child(super::panel::counts(t, p.add, p.del));
    let mut body = col().w_full().gap(14.0).px(10.0).child(col().w_full().gap(6.0).child(text(p.title.as_str()).font(STRONG.lh(21.0)).color(t.fg).wrap().selectable(true)).child(top));
    if !p.body.trim().is_empty() {
        body = body.child(
            Markdown::new(p.body.trim())
                .selectable(true)
                .wrap_anywhere(true)
                .on_link_tx(|_: &mut Ui, url, tx| visit(url, tx))
                .render(&super::talk::prose(t)),
        );
    }
    if !p.runs.is_empty() {
        let mut runs: Vec<&Check> = p.runs.iter().collect();
        runs.sort_by_key(|r| match r.state.as_str() {
            "failure" => 0,
            "pending" => 1,
            _ => 2,
        });
        let done = runs.iter().filter(|r| r.state == "success").count();
        body = body.child(
            col()
                .w_full()
                .child(row().w_full().h(28.0).center_y().child(text("检查").font(LABEL).color(t.mute).grow(1.0)).child(text(format!("{done}/{}", runs.len())).font(SMALL).color(t.mute)))
                .children(runs.iter().enumerate().map(|(i, r)| check(t, i, r))),
        );
    }
    col()
        .key("pull")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(col().key("pull-body").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(body))
        .children(foot(s, t, p))
}

fn visit(url: &str, tx: &mut Tx) {
    if url.starts_with("https://") || url.starts_with("http://") {
        let _ = tx.open_url(url);
    }
}

fn check(t: &'static Theme, i: usize, r: &Check) -> El {
    let (mark, c) = match r.state.as_str() {
        "failure" => (&icons::CLOSE, t.red),
        "pending" => (&icons::DASH, t.warm),
        _ => (&icons::CHECK, t.green),
    };
    let e = row().key(format!("check-{i}")).w_full().h(30.0).gap(8.0).center_y().radius(6.0).child(icon(mark, 14.0).color(c)).child(text(r.name.as_str()).font(BODY).color(if r.state == "success" { t.sub } else { t.fg }).grow(1.0).truncate());
    if r.url.is_empty() {
        return e;
    }
    let url = r.url.clone();
    e.hover(t.hover).on_press(move |_: &mut Ui, tx: &mut Tx| visit(&url, tx))
}

fn foot(s: &Ui, t: &'static Theme, p: &Pull) -> Option<El> {
    let e = row().w_full().px(10.0).pt(12.0).gap(8.0).center_y();
    let word = |w: &str| text(w.to_owned()).font(BODY).color(t.mute).grow(1.0).truncate();
    if !p.open() {
        return Some(e.child(word(if p.state == "MERGED" { "已合并" } else { "已关闭" })));
    }
    if let Some(now) = s.git.busy_in(&s.sel) {
        return Some(e.h(44.0).child(word(now)));
    }
    if p.draft {
        return Some(e.child(word("草稿")).child(button(t, "ready", "可以评审", true).on_press(Ui::pr_ready)));
    }
    let held = p.held();
    let way = p.ways.get(s.git.way).map_or("squash", String::as_str);
    let name = if s.git.sure { "确认合并" } else { way_name(way) };
    let mut e = e.child(word(held));
    if held.is_empty() && p.ways.len() > 1 {
        e = e.child(tool(t, "way", &icons::DOWN, "合并方式", s.menu == Some(Menu::Way)).on_press(|s: &mut Ui| toggle_menu(s, Menu::Way)));
    }
    Some(e.child(button(t, "merge", name, held.is_empty()).disabled(!held.is_empty()).on_press(Ui::merge)))
}

/// Opens the pull request where it lives.
pub fn pull_link(t: &'static Theme, url: &str) -> El {
    let url = url.to_owned();
    tool(t, "pull-link", &icons::OUT, "在浏览器中打开", false).on_press(move |_: &mut Ui, tx: &mut Tx| visit(&url, tx))
}

/// Under the box of a new session: the project's folder, or a worktree and
/// what it starts from.
pub fn place(s: &Ui, t: &'static Theme) -> Vec<El> {
    let Some(apart) = s.apart() else { return vec![] };
    let chip = |key: &'static str, i: &'static rune::Icon, name: &str| {
        row()
            .key(key)
            .h(24.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(8.0)
            .hover(t.hover)
            .press(t.hover)
            .child(icon(i, 14.0).color(t.mute))
            .child(text(name.to_owned()).font(SMALL).color(t.mute).max_w(260.0).truncate())
            .child(icon(&icons::DOWN, 12.0).color(t.mute))
    };
    let names = ["当前目录", "新 worktree"];
    let from = s.start_from();
    let mut e = row().key("place").center_y().child(chip("apart", if apart { &icons::BRANCH } else { &icons::FOLDER_BLUE }, names[usize::from(apart)]).on_press(|s: &mut Ui| toggle_menu(s, Menu::Apart)));
    if apart {
        let name = if from.is_empty() { "从默认分支".to_owned() } else { format!("从 {from}") };
        e = e.child(chip("from", &icons::COMMIT, &name).on_press(|s: &mut Ui, tx: &mut Tx| s.branch_menu(tx)));
    }
    match s.menu {
        Some(Menu::Apart) => {
            e = e.child(menu(t, "apart", Side::Bottom, Align::Start, 160.0).children([(false, &icons::FOLDER_BLUE), (true, &icons::BRANCH)].map(|(on, i)| {
                item(t, if on { "apart-new" } else { "apart-here" }, i, names[usize::from(on)], on == apart).on_press(move |s: &mut Ui| s.pick_apart(on))
            })));
        }
        Some(Menu::From) => {
            let find = s.git.find.text.trim().to_lowercase();
            let list = s.git.branches.iter().filter(|b| b.to_lowercase().contains(&find)).take(50).map(|b| {
                let pick = b.clone();
                item(t, format!("from-{b}"), &icons::COMMIT, b, b == from).on_press(move |s: &mut Ui| s.pick_from(&pick))
            });
            e = e.child(
                menu(t, "from", Side::Bottom, Align::Start, 280.0)
                    .child(row().w_full().p2(10.0, 7.0).child(field(t, &s.git.find, "find-branch", "查找分支").on_edit(|s: &mut Ui| &mut s.git.find)))
                    .child(col().key("branches").w_full().max_h(230.0).scroll(ScrollSpec::default()).children(list)),
            );
        }
        _ => {}
    }
    vec![e]
}
