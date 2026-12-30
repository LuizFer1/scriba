use std::io::{Read as _, Write as _};
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use scriba_plugin_api::{ErrorKind, Method, Response};
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

use super::address::is_public;
use super::net::{Guarded, Net};
use super::{Fetch as _, WebCall};

/// Diz sempre os mesmos endereços.
#[derive(Debug)]
struct Fixed(Vec<SocketAddr>);

impl Resolver for Fixed {
    fn resolve(
        &self,
        _: &Uri,
        _: &Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut found = self.empty();
        self.0.iter().for_each(|address| found.push(*address));
        Ok(found)
    }
}

/// Um servidor que manda `answer` a cada conexão e conta o que recebeu.
fn server(answer: Option<Vec<u8>>) -> (SocketAddr, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (tell, heard) = mpsc::channel();
    thread::spawn(move || {
        let mut open = Vec::new();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = vec![0; 4096];
            let read = stream.read(&mut request).unwrap();
            tell.send(String::from_utf8_lossy(&request[..read]).into_owned())
                .ok();
            if let Some(answer) = &answer {
                stream.write_all(answer).ok();
            }
            open.push(stream);
        }
    });
    (address, heard)
}

fn page(head: &str, body: &str) -> Option<Vec<u8>> {
    let size = body.len();
    let page =
        format!("HTTP/1.1 {head}\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n{body}");
    Some(page.into_bytes())
}

fn call() -> WebCall {
    WebCall {
        method: Method::Get,
        url: "http://api.example.com/x?y=1".parse().unwrap(),
        headers: vec![("accept".to_owned(), "text/plain".to_owned())],
        body: String::new(),
    }
}

fn fetch(net: &Net, wait: Duration) -> Result<Response, ErrorKind> {
    net.fetch(&call(), Instant::now() + wait)
        .map_err(|error| error.kind)
}

const LONG: Duration = Duration::from_secs(10);

#[test]
fn only_addresses_of_the_internet_are_public() {
    let public = |text: &str| is_public(text.parse::<IpAddr>().unwrap());
    for address in [
        "1.1.1.1",
        "100.63.255.255",
        "100.128.0.1",
        "172.15.0.1",
        "172.32.0.1",
        "223.255.255.255",
        "2606:4700::1111",
        "64:ff9b::101:101",
    ] {
        assert!(public(address), "{address}");
    }
    for address in [
        "0.0.0.0",
        "0.1.2.3",
        "10.0.0.1",
        "100.64.0.1",
        "100.127.255.255",
        "127.0.0.1",
        "169.254.169.254",
        "172.16.0.1",
        "172.31.255.255",
        "192.0.0.8",
        "192.0.2.1",
        "192.88.99.1",
        "192.168.0.1",
        "198.18.0.1",
        "198.19.255.255",
        "198.51.100.1",
        "203.0.113.1",
        "224.0.0.1",
        "240.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "::ffff:127.0.0.1",
        "::ffff:1.1.1.1",
        "::7f00:1",
        "64:ff9b::7f00:1",
        "64:ff9b::a00:1",
        "64:ff9b:1::101:101",
        "100::1",
        "2001::1",
        "2001:db8::1",
        "2002:7f00:1::",
        "3fff::1",
        "fc00::1",
        "fd12::1",
        "fe80::1",
        "fec0::1",
        "ff02::1",
    ] {
        assert!(!public(address), "{address}");
    }
}

#[test]
fn an_internal_address_is_refused_before_connecting() {
    let (address, heard) = server(page("200 OK", "segredo"));
    let public = "1.1.1.1:80".parse().unwrap();
    for found in [vec![address], vec![public, address]] {
        let net = Net::over(Guarded(Fixed(found)), false);
        assert_eq!(fetch(&net, LONG), Err(ErrorKind::Denied));
    }
    assert!(heard.try_recv().is_err());
}

#[test]
fn the_request_carries_only_what_was_asked() {
    let (address, heard) = server(page("404 Not Found\r\nSet-Cookie: a=b", "não há"));
    let net = Net::over(Fixed(vec![address]), false);
    let expected = Response {
        status: 404,
        body: "não há".to_owned(),
    };
    for _ in 0..2 {
        assert_eq!(fetch(&net, LONG), Ok(expected.clone()));
        let request = heard.recv().unwrap().to_lowercase();
        assert!(request.starts_with("get /x?y=1 http/1.1\r\n"), "{request}");
        let mut names: Vec<_> = request.lines().skip(1).collect();
        names.retain(|line| !line.is_empty());
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "accept: text/plain",
                "host: api.example.com",
                "user-agent: scriba"
            ]
        );
    }
}

#[test]
fn a_post_sends_its_body() {
    let (address, heard) = server(page("200 OK", ""));
    let net = Net::over(Fixed(vec![address]), false);
    let mut call = call();
    call.method = Method::Post;
    call.body = "oi".to_owned();
    net.fetch(&call, Instant::now() + LONG).unwrap();
    let request = heard.recv().unwrap();
    assert!(request.starts_with("POST /x?y=1 "), "{request}");
}

#[test]
fn a_redirect_is_an_answer_and_not_a_path() {
    let (other, unheard) = server(page("200 OK", "outro"));
    let head = format!("302 Found\r\nLocation: http://{other}/");
    let (address, _heard) = server(page(&head, ""));
    let net = Net::over(Fixed(vec![address]), false);
    assert_eq!(fetch(&net, LONG).map(|it| it.status), Ok(302));
    assert!(unheard.try_recv().is_err());
}

#[test]
fn an_answer_has_a_size_and_a_time() {
    let (address, _heard) = server(page("200 OK", &"x".repeat((5 << 20) + 1)));
    let net = Net::over(Fixed(vec![address]), false);
    assert_eq!(fetch(&net, LONG), Err(ErrorKind::TooLarge));
    let (address, _heard) = server(None);
    let net = Net::over(Fixed(vec![address]), false);
    let started = Instant::now();
    let answer = fetch(&net, Duration::from_millis(300));
    assert_eq!(answer, Err(ErrorKind::Offline));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn without_https_nothing_leaves() {
    let (address, heard) = server(page("200 OK", ""));
    let net = Net::over(Fixed(vec![address]), true);
    assert!(fetch(&net, LONG).is_err());
    assert!(heard.try_recv().is_err());
}

#[test]
fn behind_a_proxy_the_network_is_off() {
    let net = Net::behind_a_proxy();
    let error = net.fetch(&call(), Instant::now() + LONG).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Offline);
    assert!(error.detail.contains("proxy"));
}
