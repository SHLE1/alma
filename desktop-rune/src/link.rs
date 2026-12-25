//! alma-core as this app uses it: starting it, asking it, and hearing from
//! it. Every answer comes back to the UI thread as a change to `Ui`.

use std::io;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender as Queue, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rune::{AppHandle, Tx};
use serde_json::{Value, json};

use crate::model::{self, Page, read_list};
use crate::net::{self, Failed, Sender, Socket, enc};
use crate::ui::{Input, Online, Ui};

pub const PORT: u16 = 23011;

/// Threads here wait on a socket and parse JSON; the default 8 MB of stack is
/// never needed.
/// Sends typing one call at a time: calls side by side may arrive in any
/// order. Text typed while one is under way goes as one.
fn type_out(port: u16, ui: &AppHandle<Ui>, keys: &Receiver<(String, Input)>) {
    let mut next = None;
    while let Some((pane, mut what)) = next.take().or_else(|| keys.recv().ok()) {
        while let Ok((p, w)) = keys.try_recv() {
            match (&mut what, w) {
                (Input::Text(a), Input::Text(b)) if p == pane => a.push_str(&b),
                (_, w) => {
                    next = Some((p, w));
                    break;
                }
            }
        }
        let body = match what {
            Input::Text(t) => json!({"method": "pane.send_text", "params": {"pane_id": pane, "text": t}}),
            Input::Key(k) => json!({"method": "pane.send_keys", "params": {"pane_id": pane, "keys": [k]}}),
        };
        let r = net::post(port, "/api/herdr/rpc", &body);
        if r.is_err() {
            ui.update(move |s, _| s.report(r));
        }
    }
}

fn start(name: &str, f: impl FnOnce() + Send + 'static) {
    let _ = thread::Builder::new().name(name.into()).stack_size(512 << 10).spawn(f);
}

#[derive(Clone)]
pub struct Link {
    port: u16,
    pub ui: AppHandle<Ui>,
    /// What is typed at terminals, sent in the order it was typed.
    typed: Queue<(String, Input)>,
}

type Answer = Result<Value, Failed>;

impl Link {
    pub fn open(ui: AppHandle<Ui>) -> Link {
        let port = std::env::var("ALMA_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(PORT);
        let (typed, keys) = channel();
        let l = Link { port, ui, typed };
        let (p, back) = (l.port, l.ui.clone());
        start("typed", move || type_out(p, &back, &keys));
        let (core, events) = (l.clone(), l.clone());
        start("core", move || core.keep_core());
        start("events", move || events.follow_events());
        l
    }

    pub fn get(&self, path: String, then: impl FnOnce(&mut Ui, Answer, &mut Tx) + Send + 'static) {
        self.get_after(Duration::ZERO, path, then);
    }

    pub fn get_after(&self, wait: Duration, path: String, then: impl FnOnce(&mut Ui, Answer, &mut Tx) + Send + 'static) {
        let l = self.clone();
        start("get", move || {
            thread::sleep(wait);
            let r = net::get(l.port, &path);
            l.ui.update(move |s, tx| then(s, r, tx));
        });
    }

    pub fn post(&self, path: &'static str, body: Value, then: impl FnOnce(&mut Ui, Answer, &mut Tx) + Send + 'static) {
        self.run(move |port| net::post(port, path, &body), then);
    }

    pub fn put(&self, path: &'static str, body: Value) {
        self.run(move |port| net::request(port, "PUT", path, Some(&body), Duration::from_secs(30)), |s, r, _| s.report(r));
    }

    /// Several requests in a row, off the UI thread.
    pub fn run<T: Send + 'static>(&self, work: impl FnOnce(u16) -> T + Send + 'static, then: impl FnOnce(&mut Ui, T, &mut Tx) + Send + 'static) {
        let l = self.clone();
        start("run", move || {
            let r = work(l.port);
            l.ui.update(move |s, tx| then(s, r, tx));
        });
    }

    /// Starts alma-core, and again should it die. One that answers already (a
    /// developer's) is used as it is.
    fn keep_core(&self) {
        let mut wait = Duration::from_secs(1);
        loop {
            if self.healthy() {
                thread::sleep(Duration::from_secs(5));
                continue;
            }
            let died = spawn_core(self.port).and_then(|mut c| c.wait());
            if let Err(e) = died {
                let why = e.to_string();
                self.ui.update(move |s, _| s.online = Online::Off(why));
            }
            thread::sleep(wait);
            wait = (wait * 2).min(Duration::from_secs(30));
        }
    }

    fn healthy(&self) -> bool {
        net::get(self.port, "/api/health").is_ok_and(|v| v.get("app").and_then(Value::as_str) == Some("alma-core"))
    }

    fn follow_events(&self) {
        let mut wait = Duration::from_millis(100);
        loop {
            if let Ok(mut w) = Socket::open(self.port, "/ws/herdr?client=desktop", None) {
                wait = Duration::from_millis(250);
                self.ui.update(|s, _| s.connected());
                while let Ok(Some(m)) = w.next() {
                    if let Ok(v) = serde_json::from_slice::<Value>(&m) {
                        self.ui.update_if(move |s, tx| s.event(v, tx));
                    }
                }
                self.ui.update(|s, _| s.online = Online::Starting);
            }
            thread::sleep(wait);
            wait = (wait * 2).min(Duration::from_secs(3));
        }
    }

    pub fn watch_chat(&self, pane: &str) -> Watch {
        let (w, l, pane) = (Watch::default(), self.clone(), pane.to_owned());
        let mine = w.clone();
        start("chat", move || l.follow_chat(&mine, &pane));
        w
    }

    fn follow_chat(&self, w: &Watch, pane: &str) {
        let mut wait = Duration::from_millis(500);
        while w.alive() {
            match self.chat_once(w, pane) {
                Ok(()) => wait = Duration::from_millis(500),
                // A session just started has no transcript until it is spoken to.
                Err(f) if matches!(f.code.as_str(), "no_agent_session" | "transcript_not_found") => {
                    let p = pane.to_owned();
                    self.ui.update_if(move |s, _| s.chat_of(&p).is_some_and(|c| std::mem::replace(&mut c.load, crate::chat::Load::Ready) != crate::chat::Load::Ready));
                    wait = Duration::from_millis(500);
                }
                Err(f) => {
                    let p = pane.to_owned();
                    self.ui.update_if(move |s, _| s.chat_of(&p).is_some_and(|c| {
                        c.fail(&f.message);
                        true
                    }));
                    wait = (wait * 2).min(Duration::from_secs(5));
                }
            }
            if w.alive() {
                thread::sleep(wait);
            }
        }
    }

    /// Reads the latest page and follows it until the socket ends or the page
    /// has to be read again.
    fn chat_once(&self, w: &Watch, pane: &str) -> Result<(), Failed> {
        let v = net::get(self.port, &format!("/api/herdr/chat?pane={}&limit=60", enc(pane)))?;
        let page = Page::read(&v);
        let mut end = page.end;
        let change = |f: Box<dyn FnOnce(&mut crate::chat::Chat) + Send>| {
            let p = pane.to_owned();
            self.ui.update_if(move |s, _| {
                let mine = s.chat_of(&p).map(f).is_some();
                if mine {
                    s.load_pictures();
                }
                mine
            });
        };
        let on = v.get("settings").cloned().unwrap_or_default();
        let todos = read_list(v.get("todos"));
        change(Box::new(move |c| {
            c.replace(page);
            c.todos = todos;
            c.set_on(&on);
        }));
        let fail = |e: io::Error| Failed { code: "unreachable".into(), message: e.to_string() };
        // The server ticks every few seconds; a minute and a half of nothing is a dead socket.
        let mut ws = Socket::open(self.port, &format!("/ws/herdr/chat?pane={}&from={end}", enc(pane)), Some(Duration::from_secs(90))).map_err(fail)?;
        w.hold(ws.sender());
        while let Some(m) = ws.next().map_err(fail)? {
            if !w.alive() {
                return Ok(());
            }
            let Ok(v) = serde_json::from_slice::<Value>(&m) else { continue };
            let to = v.get("end").and_then(Value::as_f64).map(|n| n as i64);
            match v.get("type").and_then(Value::as_str) {
                // The transcript is not where we left it: read it again.
                Some("tick") if to.is_some_and(|t| t != end) => return Ok(()),
                Some("session_changed") => return Ok(()),
                Some("items") => {
                    end = to.unwrap_or(end);
                    let items = read_list(v.get("items"));
                    change(Box::new(move |c| c.upsert(items, end)));
                }
                Some("live") => {
                    let of = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
                    let (id, text) = (of("id"), of("text"));
                    change(Box::new(move |c| c.set_live(id, text)));
                }
                Some("todos") => {
                    let t = read_list(v.get("todos"));
                    change(Box::new(move |c| c.todos = t));
                }
                Some("settings") => {
                    let on = v.get("settings").cloned().unwrap_or_default();
                    change(Box::new(move |c| c.set_on(&on)));
                }
                Some("queued") => {
                    let q = read_list(v.get("queued"));
                    change(Box::new(move |c| c.set_queued(q)));
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn older(&self, pane: &str, before: i64) {
        let p = pane.to_owned();
        self.get(format!("/api/herdr/chat?pane={}&limit=60&before={before}", enc(pane)), move |s, r, _| {
            s.loading_older = false;
            let had = s.hits().len();
            if let (Ok(v), Some(c)) = (r, s.chat_of(&p)) {
                c.prepend(Page::read(&v));
                s.keep_hit(had);
                s.older_for_find();
            }
        });
    }

    pub fn watch_screen(&self, pane: &str, cols: u16, rows: u16) -> Watch {
        let (w, l, pane) = (Watch::default(), self.clone(), pane.to_owned());
        w.size.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&(cols, rows));
        let mine = w.clone();
        start("screen", move || {
            let mut wait = Duration::from_millis(300);
            while mine.alive() {
                if let Ok(mut ws) = Socket::open(l.port, &format!("/ws/herdr/screen?pane={}", enc(&pane)), None) {
                    wait = Duration::from_millis(300);
                    mine.hold(ws.sender());
                    mine.send_size();
                    while let Ok(Some(m)) = ws.next() {
                        let (p, v) = (pane.clone(), serde_json::from_slice::<Value>(&m).unwrap_or(Value::Null));
                        l.ui.update_if(move |s, _| s.screen(&p, v));
                    }
                }
                if mine.alive() {
                    thread::sleep(wait);
                }
                wait = (wait * 2).min(Duration::from_secs(5));
            }
        });
        w
    }

    /// herdr's own methods.
    pub fn type_at(&self, pane: &str, what: Input) {
        let _ = self.typed.send((pane.to_owned(), what));
    }

    pub fn rpc(&self, method: &'static str, params: Value, then: impl FnOnce(&mut Ui, Answer, &mut Tx) + Send + 'static) {
        self.post("/api/herdr/rpc", json!({"method": method, "params": params}), then);
    }

    /// Sends a message, or, to an agent whose composer is not ready yet,
    /// pastes it once it is.
    pub fn prompt(&self, pane: &str, text: &str, then: impl FnOnce(&mut Ui, Result<(), Failed>, &mut Tx) + Send + 'static) {
        let (pane, text) = (pane.to_owned(), text.to_owned());
        self.run(move |port| prompt(port, &pane, &text), then);
    }
}

pub fn prompt(port: u16, pane: &str, text: &str) -> Result<(), Failed> {
    let rpc = |method: &str, params: Value| net::post(port, "/api/herdr/rpc", &json!({"method": method, "params": params}));
    for _ in 0..30 {
        let Err(e) = rpc("agent.prompt", json!({"target": pane, "text": text})) else { return Ok(()) };
        let starting = e.code == "agent_not_ready"
            || (e.code == "unavailable" || e.code.is_empty()) && e.message.contains("still starting");
        if starting {
            thread::sleep(Duration::from_millis(500));
        } else if e.message.contains("is not an active named agent") || e.message.contains("unknown variant") {
            break;
        } else {
            return Err(e);
        }
    }
    rpc("pane.send_text", json!({"pane_id": pane, "text": format!("\x1b[200~{text}\x1b[201~")}))?;
    thread::sleep(Duration::from_millis(150));
    rpc("pane.send_keys", json!({"pane_id": pane, "keys": ["enter"]}))?;
    Ok(())
}

/// Something followed for the pane on screen; dropped with it.
#[derive(Clone, Default)]
pub struct Watch {
    over: Arc<AtomicBool>,
    socket: Arc<Mutex<Option<Sender>>>,
    size: Arc<Mutex<(u16, u16)>>,
}

impl Watch {
    fn alive(&self) -> bool {
        !self.over.load(Ordering::Acquire)
    }

    fn hold(&self, tx: Sender) {
        *self.socket.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx.clone());
        if !self.alive() {
            tx.hang_up();
        }
    }

    fn sender(&self) -> Option<Sender> {
        self.socket.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        *self.size.lock().unwrap_or_else(|e| e.into_inner()) = (cols, rows);
        self.send_size();
    }

    fn send_size(&self) {
        let (cols, rows) = *self.size.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = self.sender() {
            let _ = tx.text(&json!({"type": "size", "cols": cols, "rows": rows}).to_string());
        }
    }

    pub fn stop(&self) {
        self.over.store(true, Ordering::Release);
        if let Some(tx) = self.sender() {
            tx.hang_up();
        }
    }
}

fn core_path() -> io::Result<PathBuf> {
    if let Some(p) = std::env::var_os("ALMA_CORE") {
        return Ok(p.into());
    }
    let mut p = std::env::current_exe()?;
    p.set_file_name(if cfg!(windows) { "alma-core.exe" } else { "alma-core" });
    Ok(p)
}

/// The server ends with this process: it watches its stdin, whose other end
/// the kernel closes however this process goes.
fn spawn_core(port: u16) -> io::Result<Child> {
    let mut c = Command::new(core_path()?);
    c.args(["-with-parent", "-port", &port.to_string()]);
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    // `Child::wait` would close it.
    if let Some(stdin) = child.stdin.take() {
        std::mem::forget(stdin);
    }
    Ok(child)
}

pub fn archived(v: &Value) -> Vec<model::Archived> {
    read_list(v.get("chats"))
}
