//! A small web server for the app's own page: one thread per connection, plain
//! requests only, and when it is closed every connection ends at once.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MOST_HEAD: usize = 16 * 1024;
/// Pictures for a problem report are big, but only this computer sends those.
const MOST_BODY: usize = 1024 * 1024;
const MOST_BODY_HERE: usize = 48 * 1024 * 1024;
const MOST_CONNECTIONS: usize = 96;
/// A browser keeps its connection for the next request this long.
const IDLE: Duration = Duration::from_secs(40);
/// Someone who does not take the answer is cut off.
const SLOW: Duration = Duration::from_secs(20);

pub struct Request {
    pub method: String,
    pub url: String,
    pub peer: IpAddr,
    pub body: Vec<u8>,
    headers: Vec<(String, String)>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// The address without what follows "?".
    pub fn path(&self) -> &str {
        self.url.split(['?', '#']).next().unwrap_or("/")
    }

    pub fn query(&self, name: &str) -> Option<&str> {
        self.url.split_once('?')?.1.split('&').find_map(|pair| pair.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| v))
    }

    /// Reads one request. None: the other side has said goodbye, or talks nonsense.
    fn read(stream: &mut TcpStream, left: &mut Vec<u8>, peer: IpAddr) -> Option<Request> {
        let mut part = [0u8; 4096];
        let end = loop {
            if let Some(at) = left.windows(4).position(|w| w == b"\r\n\r\n") {
                break at;
            }
            if left.len() > MOST_HEAD {
                return None;
            }
            match stream.read(&mut part) {
                Ok(n) if n > 0 => left.extend_from_slice(&part[..n]),
                _ => return None,
            }
        };
        let head = String::from_utf8(left[..end].to_vec()).ok()?;
        left.drain(..end + 4);
        let mut lines = head.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let (method, url, version) = (first.next()?.to_string(), first.next()?.to_string(), first.next()?);
        if !version.starts_with("HTTP/1.") || !url.starts_with('/') {
            return None;
        }
        let headers: Vec<(String, String)> = lines.filter_map(|line| line.split_once(':')).map(|(n, v)| (n.trim().to_string(), v.trim().to_string())).collect();
        let mut request = Request { method, url, peer, body: Vec::new(), headers };
        if request.header("Transfer-Encoding").is_some() {
            return None; // no browser sends these small things in pieces
        }
        let length: usize = request.header("Content-Length").map_or(Some(0), |v| v.parse().ok())?;
        if length > if peer.is_loopback() { MOST_BODY_HERE } else { MOST_BODY } {
            return None;
        }
        while left.len() < length {
            match stream.read(&mut part) {
                Ok(n) if n > 0 => left.extend_from_slice(&part[..n]),
                _ => return None,
            }
        }
        request.body = left.drain(..length).collect();
        Some(request)
    }
}

pub struct Answer {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl Answer {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Answer {
        Answer { status, headers: Vec::new(), body: body.into() }
    }

    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Answer {
        // a line break in a value would start a new header
        self.headers.push((name, value.into().replace(['\r', '\n'], " ")));
        self
    }

    fn write(&self, stream: &mut TcpStream, head_only: bool, keep: bool) -> io::Result<()> {
        let reason = match self.status {
            200 => "OK",
            304 => "Not Modified",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            429 => "Too Many Requests",
            _ => "Error",
        };
        let mut out = format!("HTTP/1.1 {} {reason}\r\nContent-Length: {}\r\nConnection: {}\r\n", self.status, self.body.len(), if keep { "keep-alive" } else { "close" });
        for (name, value) in &self.headers {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
        out.push_str("\r\n");
        let mut bytes = out.into_bytes();
        if !head_only {
            bytes.extend_from_slice(&self.body);
        }
        stream.write_all(&bytes)
    }
}

type Handler = dyn Fn(&Request) -> Answer + Send + Sync;

struct Line {
    closing: AtomicBool,
    next: AtomicU64,
    open: Mutex<Vec<(u64, TcpStream)>>,
}

pub struct Server {
    line: Arc<Line>,
    address: SocketAddr,
}

impl Server {
    /// Starts answering. `handle` runs on the thread of its connection and may take its time.
    pub fn start(ip: Ipv4Addr, port: u16, handle: Arc<Handler>) -> io::Result<Server> {
        let listener = TcpListener::bind((ip, port))?;
        let address = listener.local_addr()?;
        let line = Arc::new(Line { closing: AtomicBool::new(false), next: AtomicU64::new(0), open: Mutex::new(Vec::new()) });
        let ours = line.clone();
        std::thread::Builder::new().name("ntl-page".into()).spawn(move || {
            for stream in listener.incoming() {
                if ours.closing.load(Relaxed) {
                    return; // the port is free again as soon as the listener is gone
                }
                let Ok(stream) = stream else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                let (Ok(peer), Ok(ear)) = (stream.peer_addr(), stream.try_clone()) else { continue };
                let number = ours.next.fetch_add(1, Relaxed);
                {
                    let mut open = ours.open.lock().unwrap();
                    if open.len() >= MOST_CONNECTIONS {
                        continue;
                    }
                    open.push((number, ear));
                }
                let (line, handle) = (ours.clone(), handle.clone());
                let started = std::thread::Builder::new().name("ntl-answer".into()).spawn(move || {
                    converse(stream, peer.ip(), &line, &*handle);
                    line.open.lock().unwrap().retain(|(n, _)| *n != number);
                });
                if started.is_err() {
                    ours.open.lock().unwrap().retain(|(n, _)| *n != number);
                }
            }
        })?;
        Ok(Server { line, address })
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// Stops listening and hangs up on everybody.
    pub fn close(self) {
        self.line.closing.store(true, Relaxed);
        // the listening thread only looks up when somebody knocks
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port())), Duration::from_millis(300));
        for (_, stream) in self.line.open.lock().unwrap().iter() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

fn converse(mut stream: TcpStream, peer: IpAddr, line: &Line, handle: &Handler) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(IDLE));
    let _ = stream.set_write_timeout(Some(SLOW));
    let mut left = Vec::new();
    while !line.closing.load(Relaxed) {
        let Some(request) = Request::read(&mut stream, &mut left, peer) else { break };
        let keep = !request.header("Connection").is_some_and(|c| c.eq_ignore_ascii_case("close")) && !line.closing.load(Relaxed);
        if handle(&request).write(&mut stream, request.method == "HEAD", keep).is_err() || !keep {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn talk(port: u16, text: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(text.as_bytes()).unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    #[test]
    fn answers_and_hangs_up_when_closed() {
        let server = Server::start(Ipv4Addr::LOCALHOST, 0, Arc::new(|r: &Request| {
            if r.path() == "/wait" {
                std::thread::sleep(Duration::from_millis(1500));
            }
            Answer::new(200, format!("{} {} {:?} {}", r.method, r.path(), r.query("a"), String::from_utf8_lossy(&r.body))).with("X-Test", "one\r\ntwo")
        }))
        .unwrap();
        let port = server.port();
        // two requests on one connection, the second one with a body
        let answer = talk(port, "GET /x?a=1 HTTP/1.1\r\nHost: a\r\n\r\nPOST /y HTTP/1.1\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert!(answer.contains("GET /x Some(\"1\") HTTP/1.1 200 OK") && answer.ends_with("POST /y None hello"), "{answer}");
        assert!(answer.contains("X-Test: one  two\r\n"));
        // nonsense gets no answer
        for bad in ["hello\r\n\r\n", "GET http://elsewhere/ HTTP/1.1\r\n\r\n", "POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n", "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n"] {
            assert_eq!(talk(port, bad), "", "{bad}");
        }
        // somebody who is waiting for an answer is cut off
        let waiting = std::thread::spawn(move || {
            let from = Instant::now();
            (talk(port, "GET /wait HTTP/1.1\r\n\r\n"), from.elapsed())
        });
        std::thread::sleep(Duration::from_millis(200));
        server.close();
        let (answer, took) = waiting.join().unwrap();
        assert!(answer.is_empty() && took < Duration::from_millis(1200), "{took:?} {answer}");
        std::thread::sleep(Duration::from_millis(50));
        assert!(Server::start(Ipv4Addr::LOCALHOST, port, Arc::new(|_: &Request| Answer::new(200, ""))).is_ok(), "the port is free again");
    }
}
