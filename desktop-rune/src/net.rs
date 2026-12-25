//! The two things this app says to alma-core over loopback: plain HTTP
//! requests, and a WebSocket. Small enough not to need a client library.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

const JSON: &str = "application/json";

const CONNECT: Duration = Duration::from_secs(3);

/// The largest answer read: a file view or a page of chat, never more.
const MAX_BODY: u64 = 64 << 20;

fn connect(port: u16) -> io::Result<TcpStream> {
    let s = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), CONNECT)?;
    s.set_nodelay(true)?;
    Ok(s)
}

/// A string as one query value.
pub fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// What a request came to: the server's error text, or why it gave none.
#[derive(Clone, Debug, PartialEq)]
pub struct Failed {
    pub code: String,
    pub message: String,
}

impl Failed {
    fn io(e: io::Error) -> Failed {
        Failed { code: "unreachable".into(), message: e.to_string() }
    }
}

pub fn get(port: u16, path: &str) -> Result<Value, Failed> {
    request(port, "GET", path, None, Duration::from_secs(30))
}

pub fn post(port: u16, path: &str, body: &Value) -> Result<Value, Failed> {
    request(port, "POST", path, Some(body), Duration::from_secs(120))
}

pub fn bytes(port: u16, path: &str) -> Result<Vec<u8>, Failed> {
    let (status, bytes) = exchange(port, "GET", path, JSON, &[], Duration::from_secs(30)).map_err(Failed::io)?;
    if status == 200 { Ok(bytes) } else { Err(Failed { code: status.to_string(), message: String::new() }) }
}

/// Bytes for alma-core to keep.
pub fn upload(port: u16, kind: &str, bytes: &[u8]) -> Result<Value, Failed> {
    answer(exchange(port, "POST", "/api/herdr/upload", kind, bytes, Duration::from_secs(60)))
}

pub fn request(port: u16, method: &str, path: &str, body: Option<&Value>, wait: Duration) -> Result<Value, Failed> {
    let body = body.map(Value::to_string).unwrap_or_default();
    answer(exchange(port, method, path, JSON, body.as_bytes(), wait))
}

fn answer(r: io::Result<(u16, Vec<u8>)>) -> Result<Value, Failed> {
    let (status, bytes) = r.map_err(Failed::io)?;
    let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
        let part = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        return Err(Failed { code: part("code"), message: e.as_str().map_or_else(|| part("message"), str::to_owned) });
    }
    if status >= 400 {
        return Err(Failed { code: status.to_string(), message: String::from_utf8_lossy(&bytes).chars().take(200).collect() });
    }
    Ok(v)
}

fn exchange(port: u16, method: &str, path: &str, kind: &str, body: &[u8], wait: Duration) -> io::Result<(u16, Vec<u8>)> {
    let mut s = connect(port)?;
    s.set_read_timeout(Some(wait))?;
    s.set_write_timeout(Some(wait))?;
    // HTTP/1.0, so that the answer ends with the connection and is never chunked.
    let head = format!(
        "{method} {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes())?;
    s.write_all(body)?;
    let mut r = BufReader::new(s);
    let (status, length) = read_head(&mut r)?;
    let mut out = Vec::new();
    r.take(length.unwrap_or(MAX_BODY).min(MAX_BODY)).read_to_end(&mut out)?;
    if length.is_some_and(|n| n != out.len() as u64) {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok((status, out))
}

/// The status and the body's length, where the server gives one.
fn read_head(r: &mut impl BufRead) -> io::Result<(u16, Option<u64>)> {
    let mut line = String::new();
    r.read_line(&mut line)?;
    let status = line.split(' ').nth(1).and_then(|c| c.parse().ok()).ok_or(io::ErrorKind::InvalidData)?;
    let mut length = None;
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let l = line.trim_end();
        if l.is_empty() {
            return Ok((status, length));
        }
        if let Some((k, v)) = l.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            length = v.trim().parse().ok();
        }
    }
}

/// The half of a socket that can be sent on, or hung up, from any thread.
#[derive(Clone)]
pub struct Sender(Arc<Mutex<TcpStream>>);

impl Sender {
    pub fn text(&self, s: &str) -> io::Result<()> {
        self.frame(1, s.as_bytes())
    }

    fn frame(&self, op: u8, data: &[u8]) -> io::Result<()> {
        let f = client_frame(op, data);
        self.0.lock().unwrap_or_else(|e| e.into_inner()).write_all(&f)
    }

    pub fn hang_up(&self) {
        let _ = self.0.lock().unwrap_or_else(|e| e.into_inner()).shutdown(Shutdown::Both);
    }
}

fn client_frame(op: u8, data: &[u8]) -> Vec<u8> {
    // Masking guards proxies between a browser and a server; there are none on
    // loopback, so a fixed mask is as good as any.
    const MASK: [u8; 4] = [0x5a, 0x17, 0xc3, 0x2e];
    let mut f = vec![0x80 | op];
    match data.len() {
        n @ 0..=125 => f.push(0x80 | n as u8),
        n @ 126..=0xffff => {
            f.push(0x80 | 126);
            f.extend((n as u16).to_be_bytes());
        }
        n => {
            f.push(0x80 | 127);
            f.extend((n as u64).to_be_bytes());
        }
    }
    f.extend(MASK);
    f.extend(data.iter().enumerate().map(|(i, b)| b ^ MASK[i % 4]));
    f
}

pub struct Socket {
    r: BufReader<TcpStream>,
    tx: Sender,
}

impl Socket {
    /// `silence`: how long to hear nothing before `next` gives up.
    pub fn open(port: u16, path: &str, silence: Option<Duration>) -> io::Result<Socket> {
        let mut s = connect(port)?;
        s.set_write_timeout(Some(Duration::from_secs(10)))?;
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        s.write_all(
            format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Key: YWxtYS1ydW5lLWFwcC4uLg==\r\nSec-WebSocket-Version: 13\r\n\r\n"
            )
            .as_bytes(),
        )?;
        let tx = Sender(Arc::new(Mutex::new(s.try_clone()?)));
        let mut r = BufReader::new(s);
        let (status, _) = read_head(&mut r)?;
        if status != 101 {
            return Err(io::Error::other(format!("status {status}")));
        }
        r.get_ref().set_read_timeout(silence)?;
        Ok(Socket { r, tx })
    }

    pub fn sender(&self) -> Sender {
        self.tx.clone()
    }

    /// The next text message, or `None` once the server has closed.
    pub fn next(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut msg = Vec::new();
        loop {
            let mut h = [0u8; 2];
            self.r.read_exact(&mut h)?;
            let len = match h[1] & 0x7f {
                126 => {
                    let mut n = [0u8; 2];
                    self.r.read_exact(&mut n)?;
                    u64::from(u16::from_be_bytes(n))
                }
                127 => {
                    let mut n = [0u8; 8];
                    self.r.read_exact(&mut n)?;
                    u64::from_be_bytes(n)
                }
                n => u64::from(n),
            };
            if h[1] & 0x80 != 0 || len + msg.len() as u64 > MAX_BODY {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let at = msg.len();
            match h[0] & 0x0f {
                op @ (8..=10) => {
                    let mut data = vec![0; len as usize];
                    self.r.read_exact(&mut data)?;
                    match op {
                        8 => return Ok(None),
                        9 => self.tx.frame(10, &data)?,
                        _ => {}
                    }
                }
                _ => {
                    msg.resize(at + len as usize, 0);
                    self.r.read_exact(&mut msg[at..])?;
                    if h[0] & 0x80 != 0 {
                        return Ok(Some(msg));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn serve(answer: impl FnOnce(TcpStream) + Send + 'static) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        thread::spawn(move || answer(l.accept().unwrap().0));
        port
    }

    fn skip_head(s: &TcpStream) {
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut l = String::new();
        while l != "\r\n" {
            l.clear();
            r.read_line(&mut l).unwrap();
        }
    }

    #[test]
    fn errors_carry_the_servers_words() {
        let port = serve(|mut s| {
            skip_head(&s);
            s.write_all(b"HTTP/1.0 404 Not Found\r\n\r\n{\"error\":{\"code\":\"pane_not_found\",\"message\":\"gone\"}}").unwrap();
        });
        let e = get(port, "/x").unwrap_err();
        assert_eq!((e.code.as_str(), e.message.as_str()), ("pane_not_found", "gone"));
    }

    #[test]
    fn a_cut_off_answer_is_an_error() {
        let port = serve(|mut s| {
            skip_head(&s);
            s.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 50\r\n\r\n{}").unwrap();
        });
        assert_eq!(get(port, "/x").unwrap_err().code, "unreachable");
    }

    #[test]
    fn a_socket_joins_fragments_and_answers_pings() {
        let port = serve(|mut s| {
            skip_head(&s);
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n").unwrap();
            s.write_all(&[0x01, 2, b'a', b'b']).unwrap(); // text, not final
            s.write_all(&[0x89, 1, b'p']).unwrap(); // a ping in between
            s.write_all(&[0x80, 1, b'c']).unwrap(); // its last part
            let mut pong = [0u8; 7];
            s.read_exact(&mut pong).unwrap();
            assert_eq!((pong[0], pong[1]), (0x8a, 0x81));
            s.write_all(&[0x88, 0]).unwrap();
        });
        let mut w = Socket::open(port, "/ws", None).unwrap();
        assert_eq!(w.next().unwrap().unwrap(), b"abc");
        assert_eq!(w.next().unwrap(), None);
    }

    #[test]
    fn query_values_are_escaped() {
        assert_eq!(enc("w2:p7/界"), "w2%3Ap7%2F%E7%95%8C");
    }
}
