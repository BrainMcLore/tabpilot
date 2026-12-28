mod browser;
mod cdp;
mod update;

use anyhow::{Context, Result};
use axum::{
    Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use browser::{Browser, Command};
use qrcodegen::{QrCode, QrCodeEcc};
use rand::{Rng, rngs::OsRng};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, sync::Notify};

const PORT: u16 = 8787;
const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
fn token() -> String {
    format!("{:032x}", OsRng.r#gen::<u128>())
}

struct Pairing {
    secret: String,
    pin: String,
    qr: String,
    attempts: Vec<Instant>,
    seen: Option<Instant>,
}
impl Pairing {
    fn new(base: &str) -> Self {
        let secret = token();
        let code = QrCode::encode_text(&format!("{base}/#{secret}"), QrCodeEcc::Medium).unwrap();
        let n = code.size();
        let mut path = String::new();
        for y in 0..n {
            for x in 0..n {
                if code.get_module(x, y) {
                    path.push_str(&format!("M{x} {y}h1v1h-1z"));
                }
            }
        }
        let qr = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-4 -4 {0} {0}' shape-rendering='crispEdges'><rect x='-4' y='-4' width='{0}' height='{0}' fill='white'/><path d='{path}'/></svg>",
            n + 8
        );
        Self {
            secret,
            qr,
            pin: format!("{:06}", OsRng.gen_range(0..1_000_000)),
            attempts: vec![],
            seen: None,
        }
    }
    fn check(&mut self, code: &str) -> Result<(), StatusCode> {
        self.attempts
            .retain(|t| t.elapsed() < Duration::from_secs(60));
        if self.attempts.len() >= 6 {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        if self.pin != code {
            self.attempts.push(Instant::now());
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(())
    }
}
#[derive(Clone)]
struct App {
    pair: Arc<Mutex<Pairing>>,
    admin: String,
    base: String,
    browser: Arc<Mutex<Browser>>,
    stop: Arc<Notify>,
    updates: update::Updater,
}
type Reply = Result<Json<Value>, StatusCode>;
fn auth(h: &HeaderMap, secret: &str) -> bool {
    h.get("authorization")
        .is_some_and(|v| v == &format!("Bearer {secret}"))
}
#[derive(Deserialize)]
struct Admin {
    action: String,
    browser: Option<String>,
}
async fn admin(State(app): State<App>, h: HeaderMap, Json(req): Json<Admin>) -> Reply {
    if !auth(&h, &app.admin) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    if req.action == "checkUpdate" {
        app.updates.check_now();
    }
    if req.action == "restart" {
        app.updates.restart().map_err(|e| {
            eprintln!("Restart failed: {e}");
            StatusCode::CONFLICT
        })?;
        app.stop.notify_one();
        return Ok(Json(json!({})));
    }
    if req.action == "stop" {
        app.stop.notify_one();
        return Ok(Json(json!({})));
    }
    if req.action == "reset" {
        *app.pair.lock().unwrap() = Pairing::new(&app.base);
    }
    let browser = app.browser.clone();
    let prefs = tokio::task::spawn_blocking(move || {
        let mut b = browser.lock().unwrap();
        if req.action == "select" && !b.select(req.browser.as_deref().unwrap_or("")) {
            return Err(StatusCode::CONFLICT);
        }
        Ok(b.prefs())
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
    let p = app.pair.lock().unwrap();
    Ok(Json(
        json!({"base":app.base,"pin":p.pin,"qr":p.qr,"key":p.secret,
        "online":p.seen.is_some_and(|t|t.elapsed().as_secs()<10),"prefs":prefs,
        "version":update::CURRENT,"update":app.updates.status()}),
    ))
}
#[derive(Deserialize)]
struct Login {
    pin: String,
}
async fn login(State(app): State<App>, Json(data): Json<Login>) -> Reply {
    let mut p = app.pair.lock().unwrap();
    p.check(&data.pin)?;
    Ok(Json(json!({"key":p.secret})))
}

async fn control(State(app): State<App>, h: HeaderMap, Json(cmd): Json<Command>) -> Reply {
    {
        let mut p = app.pair.lock().unwrap();
        if !auth(&h, &p.secret) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        p.seen = Some(Instant::now());
    }
    tokio::task::spawn_blocking(move || {
        let mut b = app.browser.lock().unwrap();
        if !auth(&h, &app.pair.lock().unwrap().secret) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        let response = match b.run(cmd) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("{e:#}");
                json!({"error":e.to_string()})
            }
        };
        Ok(Json(json!({"browser":b.selected(), "data":response})))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}

fn dashboard(addr: SocketAddrV4, app: &App) -> String {
    format!("http://{addr}/pc#{}", app.admin)
}

// A second launch reopens the existing dashboard. Its key is never returned
// to the caller. A web page cannot initiate this native-only POST.
fn reopen(addr: SocketAddrV4) -> std::io::Result<bool> {
    let mut stream = TcpStream::connect_timeout(&addr.into(), Duration::from_secs(1))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    write!(
        stream,
        "POST /reopen HTTP/1.1\r\nHost: {addr}\r\nX-TabPilot-Launch: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )?;
    let mut buf = [0; 12];
    stream.read_exact(&mut buf)?;
    Ok(&buf == b"HTTP/1.1 204")
}

fn routes(app: App, addr: SocketAddrV4) -> Router {
    let mut router = Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/remote.html")) }),
        )
        .route(
            "/app.css",
            get(|| async {
                (
                    [("content-type", "text/css")],
                    include_str!("../web/app.css"),
                )
            }),
        )
        .route(
            "/locales.js",
            get(|| async {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    concat!("const locales = ", include_str!("../web/locales.json"), ";"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [("content-type", "text/javascript")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route(
            "/icons.svg",
            get(|| async {
                (
                    [("content-type", "image/svg+xml")],
                    include_str!("../web/icons.svg"),
                )
            }),
        )
        .route(
            "/font.woff2",
            get(|| async {
                (
                    [("content-type", "font/woff2")],
                    include_bytes!("../web/font.woff2").as_slice(),
                )
            }),
        )
        .route(
            "/latin.woff2",
            get(|| async {
                (
                    [("content-type", "font/woff2")],
                    include_bytes!("../web/latin.woff2").as_slice(),
                )
            }),
        )
        .route(
            "/favicon.ico",
            get(|| async {
                (
                    [("content-type", "image/x-icon")],
                    include_bytes!("../assets/tabpilot.ico").as_slice(),
                )
            }),
        )
        .route(
            "/licenses",
            get(|| async {
                concat!(
                    include_str!("../web/LICENSE-Manrope.txt"),
                    "\n\n",
                    include_str!("../web/LICENSE-Lucide.txt")
                )
            }),
        )
        .route("/pair", post(login))
        .route("/control", post(control));
    if addr.ip().is_loopback() {
        router = router
            .route(
                "/pc",
                get(|| async { Html(include_str!("../web/pc.html")) }),
            )
            .route("/admin", post(admin))
            .route(
                "/reopen",
                post(move |State(app): State<App>, h: HeaderMap| async move {
                    if h.contains_key("origin")
                        || !h.get("x-tabpilot-launch").is_some_and(|v| v == "1")
                    {
                        return StatusCode::FORBIDDEN;
                    }
                    if env::var_os("TABPILOT_NO_OPEN").is_none() {
                        let _ = webbrowser::open(&dashboard(addr, &app));
                    }
                    StatusCode::NO_CONTENT
                }),
            );
    }
    let mask = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .find_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v) if v.ip == *addr.ip() => Some(v.netmask),
            _ => None,
        })
        .unwrap_or(Ipv4Addr::BROADCAST);
    let guard = move |req: Request, next: Next| async move {
        let h = req.headers();
        if !addr.ip().is_loopback() {
            let Some(ConnectInfo(SocketAddr::V4(peer))) =
                req.extensions().get::<ConnectInfo<SocketAddr>>()
            else {
                return StatusCode::FORBIDDEN.into_response();
            };
            if !peer.ip().is_private() || *peer.ip() & mask != *addr.ip() & mask {
                return StatusCode::FORBIDDEN.into_response();
            }
        }
        if !h.get("host").is_some_and(|v| v == &addr.to_string())
            || h.get("origin")
                .is_some_and(|v| v != &format!("http://{addr}"))
        {
            return StatusCode::FORBIDDEN.into_response();
        }
        let mut r: Response = next.run(req).await;
        let h = r.headers_mut();
        h.insert("cache-control", "no-store".parse().unwrap());
        h.insert("referrer-policy", "no-referrer".parse().unwrap());
        h.insert("x-content-type-options", "nosniff".parse().unwrap());
        h.insert("content-security-policy","default-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'".parse().unwrap());
        r
    };
    router
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(middleware::from_fn(guard))
        .with_state(app)
}

fn lan() -> Option<Ipv4Addr> {
    let route = (|| {
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect("192.0.2.1:80").ok()?;
        Some(s.local_addr().ok()?.ip())
    })();
    let mut candidates = if_addrs::get_if_addrs()
        .ok()?
        .into_iter()
        .filter_map(|i| {
            if let std::net::IpAddr::V4(ip) = i.ip()
                && ip.is_private()
                && !i.is_p2p
                && ![
                    "virtual",
                    "vpn",
                    "tailscale",
                    "docker",
                    "vmware",
                    "vethernet",
                    "zerotier",
                ]
                .iter()
                .any(|s| i.name.to_lowercase().contains(s))
            {
                Some(ip)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    candidates.sort_by_key(|ip| {
        (
            Some(std::net::IpAddr::V4(*ip)) != route,
            ip.octets()[0] != 192,
        )
    });
    candidates.into_iter().next()
}

#[tokio::main]
async fn main() -> Result<()> {
    update::wait_for_old()?;
    let ip = match env::var("TABPILOT_IP") {
        Ok(s) => s.parse::<Ipv4Addr>()?,
        Err(_) => {
            lan().context("No local network found. Connect to Wi-Fi and restart TabPilot.")?
        }
    };
    anyhow::ensure!(
        ip.is_private() || ip == LOCAL,
        "Choose a private IPv4 address."
    );
    let port = env::var("TABPILOT_PORT")
        .unwrap_or_default()
        .parse()
        .unwrap_or(PORT);
    let pc = SocketAddrV4::new(LOCAL, port);
    let phone = SocketAddrV4::new(ip, port);
    let local = match TcpListener::bind(pc).await {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && reopen(pc).unwrap_or(false) => {
            return Ok(());
        }
        Err(e) => return Err(e).context("Could not bind the TabPilot port"),
    };
    let remote = if pc != phone {
        Some(TcpListener::bind(phone).await?)
    } else {
        None
    };
    let base = format!("http://{phone}");
    let app = App {
        admin: token(),
        pair: Arc::new(Mutex::new(Pairing::new(&base))),
        base,
        browser: Arc::new(Mutex::new(Browser::new()?)),
        stop: Arc::new(Notify::new()),
        updates: update::Updater::start(&Browser::data_dir()),
    };
    if let Some(listener) = remote {
        let router = routes(app.clone(), phone);
        tokio::spawn(async move {
            if let Err(e) = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            {
                eprintln!("{e}")
            }
        });
    }
    let url = dashboard(pc, &app);
    println!(
        "TabPilot\nOn your PC, open {url}\nOn your phone, open http://{phone}\nKeep this window open. Press Ctrl+C to stop TabPilot."
    );
    if env::var_os("TABPILOT_NO_OPEN").is_none() {
        let _ = webbrowser::open(&url);
    }
    let notify = app.stop.clone();
    axum::serve(local, routes(app.clone(), pc))
        .with_graceful_shutdown(async move {
            tokio::select! { _=notify.notified()=>(),_=tokio::signal::ctrl_c()=>() }
        })
        .await?;
    app.updates.stop();
    app.browser.lock().unwrap().close();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_is_limited_and_reset_revokes() {
        let mut p = Pairing::new("http://127.0.0.1:8787");
        let pin = p.pin.clone();
        assert_eq!(p.check(&pin), Ok(()));
        for _ in 0..6 {
            assert_eq!(p.check("-"), Err(StatusCode::UNAUTHORIZED))
        }
        assert_eq!(p.check(&pin), Err(StatusCode::TOO_MANY_REQUESTS));
        assert_ne!(p.secret, Pairing::new("http://127.0.0.1:8787").secret);
    }
}
