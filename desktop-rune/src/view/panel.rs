//! The side panel: files, changes, or the threads this session leads.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};

use rune_kit_core::file_icon;

use rune::{El, GrowthSpec, ScrollSpec, Tx, col, el, icon, row, text};

use super::{HEAD, git, remark, tool};
use crate::icons;
use crate::model::{Changed, Child};
use crate::theme::*;
use crate::ui::{Diff, Node, Panel, Ui, base};

pub fn view(s: &Ui, p: &Panel, t: &'static Theme) -> El {
    let (w, name, extra, body) = match p {
        Panel::Children => {
            let all = s.threads();
            let done = all.iter().filter(|c| matches!(c.state.as_str(), "done" | "idle")).count();
            (320.0, "子任务".to_owned(), Some(text(format!("{done}/{}", all.len())).font(BODY).color(t.mute)), list("children").children(all.iter().map(|c| child(t, c))))
        }
        Panel::Changes { of, open } => {
            let own = s.git.span.of.is_empty();
            let sum = of.as_ref().map(|c| counts(t, c.add, c.del).key("sum"));
            let body = match of {
                None => list("changes"),
                Some(c) if c.files.is_empty() => list("changes").child(row().w_full().px(10.0).py(6.0).child(text("没有改动").font(BODY).color(t.mute))),
                Some(c) => col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .child(list("changes").children(c.files.iter().map(|f| changed(s, t, f, open.as_ref()))))
                    .children(own.then(|| git::commit_box(s, t, c.files.len())).flatten()),
            };
            (480.0, String::new(), sum, body)
        }
        Panel::Pull(p) => (
            420.0,
            p.as_ref().map_or_else(|| "PR".to_owned(), |p| format!("PR #{}", p.number)),
            p.as_ref().map(|p| git::pull_link(t, &p.url)),
            git::pull(s, t, p.as_ref()),
        ),
        Panel::Helper(h) => (460.0, h.name.clone(), None, super::talk::aside(s, &h.chat, t)),
        Panel::Files { file: Some((path, txt)), .. } => {
            let lines = txt.as_ref().map_or(0, |x| x.lines.len());
            let body = col().key("file").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(
                col()
                    .w_full()
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        lines,
                        18.0,
                        |_: &Ui, i| Cow::Owned(i.to_string()),
                        move |s: &Ui, i| {
                            let x = if let Some(Panel::Files { file: Some((_, x)), .. }) = &s.panel { x.as_ref() } else { None };
                            let l = x.and_then(|x| x.lines.get(i));
                            let marks = x.and_then(|x| x.colours.get(i)).map_or(&[][..], Vec::as_slice);
                            let path = if let Some(Panel::Files { file: Some((p, _)), .. }) = &s.panel { p.as_str() } else { "" };
                            let code = crate::code::painted(l.map_or("", String::as_str), marks, 0, t.dark).font(CODE).color(t.fg).grow(1.0).shrink().wrap().selectable(true);
                            col().w_full().child(remark::line(s, t, path, true, i, i as i64 + 1, code)).children(remark::write(s, t, path, true, i))
                        },
                    )
                    .virtual_rows_version((path, lines, s.git.remark.as_ref().map(|r| (r.from, r.to, r.held, r.text.text.as_str())))),
            );
            let back = tool(t, "back", &icons::BACK, "返回", false).on_press(|s: &mut Ui| s.open_file(None));
            (520.0, base(path).to_owned(), Some(back), body)
        }
        Panel::Files { dirs, open, .. } => {
            let mut out = Vec::new();
            tree(t, dirs, open, "", 0, &mut out);
            (320.0, "文件".to_owned(), None, list("files").children(out))
        }
    };
    col()
        .key("panel")
        .w(w)
        .h_full()
        .child(
            row()
                .w_full()
                .h(HEAD)
                .pl(16.0)
                .pr(8.0)
                .gap(8.0)
                .center_y()
                .window_drag()
                .child(if matches!(p, Panel::Changes { .. }) { remark::title(s, t) } else { text(name).font(STRONG).color(t.fg).grow(1.0).truncate() })
                .children(extra)
                .child(tool(t, "close-panel", &icons::CLOSE, "关闭", false).on_press(|s: &mut Ui| s.panel = None)),
        )
        .child(col().w_full().grow(1.0).min_h(0.0).pl(8.0).pr(8.0).pb(12.0).child(body))
}

fn list(key: &'static str) -> El {
    col().key(key).w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default())
}

fn state(s: &str) -> &'static str {
    match s {
        "needs_you" => "待处理",
        "error" => "出错",
        "stopped" | "missing" => "已停止",
        _ => "",
    }
}

/// A word only for a thread that needs a look; a done one steps back.
fn child(t: &'static Theme, c: &Child) -> El {
    let done = matches!(c.state.as_str(), "done" | "idle");
    let e = row()
        .key(c.reference.clone())
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(8.0)
        .child(if done { icons::quiet(t, &c.agent, 16.0) } else { icons::logo(t, &c.agent, 16.0) })
        .child(text(c.title.as_str()).font(BODY).color(if done { t.mute } else { t.fg }).grow(1.0).truncate())
        .children(done.then(|| icon(&icons::CHECK, 14.0).color(t.mute)))
        .child(text(state(&c.state)).font(SMALL).color(t.sub));
    match c.pane().map(str::to_owned) {
        Some(p) => e.hover(t.hover).on_press(move |s: &mut Ui, tx: &mut Tx| s.open(&p, tx)),
        None => e,
    }
}

pub fn counts(t: &'static Theme, add: i64, del: i64) -> El {
    let e = row().gap(6.0);
    if add < 0 {
        return e.child(text("二进制").font(SMALL).color(t.mute));
    }
    e.children((add > 0).then(|| text(format!("+{add}")).font(SMALL).color(t.green))).children((del > 0).then(|| text(format!("−{del}")).font(SMALL).color(t.red)))
}

fn changed(s: &Ui, t: &'static Theme, f: &Changed, open: Option<&(String, Diff)>) -> El {
    let shown = open.filter(|o| o.0 == f.path);
    let path = f.path.clone();
    let name = base(&f.path);
    let dir = f.path.strip_suffix(name).unwrap_or_default().trim_end_matches('/');
    let mut head = row()
        .key("head")
        .grow(1.0)
        .shrink()
        .h(34.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .hover(t.hover)
        .child(icon(file_icon(name), 16.0).color(kind(t, name)))
        .child(text(name).font(BODY).color(t.fg))
        .child(text(dir).font(SMALL).color(t.mute).grow(1.0).truncate());
    if f.new {
        head = head.child(text("新").font(SMALL).color(t.mute));
    }
    let mut e = col().key(f.path.clone()).w_full().child(
        row().w_full().children(s.standing().filter(|_| s.git.span.of.is_empty()).map(|_| git::tick(t, &f.path, !s.git.skip.contains(&f.path)))).child(head.child(counts(t, f.add, f.del)).on_press(move |s: &mut Ui| s.open_diff(&path))),
    );
    if let Some((_, d)) = shown
        && let Some(lines) = &d.lines
    {
        e = e.child(super::diff::view(t, &f.path, lines, Some(s)).mb(6.0));
        if d.truncated {
            e = e.child(row().px(10.0).child(text("…").font(CODE).color(t.mute)));
        }
    }
    e
}

/// A file's colour: its language's own.
fn kind(t: &'static Theme, name: &str) -> rune::Color {
    let (dark, light) = match name.rsplit_once('.').map_or("", |n| n.1) {
        "go" | "css" | "scss" => (0x5cc8e6, 0x0e7490),
        "ts" | "tsx" | "py" | "c" | "h" | "cpp" => (0x6ea8fe, 0x2459c4),
        "js" | "jsx" | "mjs" | "cjs" | "json" => (0xe8c95a, 0x8a6100),
        "rs" | "html" | "swift" | "java" | "kt" => (0xff9a5c, 0xb8500f),
        "sh" | "vue" | "yml" | "yaml" | "toml" => (0x7fd0a0, 0x1c7a45),
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" => (0xc79bff, 0x7a3fc0),
        _ => return t.mute,
    };
    rune::Color::srgb(if t.dark { dark } else { light })
}

fn tree(t: &'static Theme, dirs: &HashMap<String, Vec<Node>>, open: &BTreeSet<String>, at: &str, depth: usize, out: &mut Vec<El>) {
    for n in dirs.get(at).into_iter().flatten() {
        let on = n.dir && open.contains(&n.path);
        let path = n.path.clone();
        let mut r = row().key(n.path.clone()).w_full().h(28.0).pl(8.0 + 16.0 * depth as f32).pr(8.0).gap(6.0).center_y().radius(6.0).hover(t.hover);
        r = if n.dir {
            r.child(icon(&icons::RIGHT, 12.0).icon_rotation(if on { std::f32::consts::FRAC_PI_2 } else { 0.0 }).color(t.mute)).child(icon(&icons::FOLDER, 16.0).color(t.mute))
        } else {
            r.child(el().size(12.0, 12.0)).child(icon(file_icon(&n.name), 16.0).color(kind(t, &n.name)))
        };
        r = r.child(text(n.name.as_str()).font(BODY).color(t.fg).grow(1.0).truncate());
        let dir = n.dir;
        out.push(r.on_press(move |s: &mut Ui| if dir { s.toggle_dir(&path) } else { s.open_file(Some(&path)) }));
        if on {
            tree(t, dirs, open, &n.path, depth + 1, out);
        }
    }
}
