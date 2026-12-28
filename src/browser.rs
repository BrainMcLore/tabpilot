use crate::cdp::Cdp;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command as Process, Stdio},
    thread,
    time::Duration,
};
use url::Url;

#[derive(Debug, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TrackKind {
    Quality,
    Audio,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum Command {
    Open {
        url: String,
    },
    State,
    Toggle,
    Mute,
    Fullscreen,
    Tracks {
        id: String,
        kind: TrackKind,
        key: Option<String>,
    },
    Skip,
    Seek {
        value: f64,
    },
    Position {
        value: f64,
    },
    Volume {
        value: f64,
    },
    Speed {
        value: f64,
    },
    Screen,
    Click {
        id: String,
        x: f64,
        y: f64,
    },
    Scroll {
        value: f64,
    },
    Back,
    Forward,
    Reload,
    Type {
        text: String,
    },
    Enter,
    Escape,
    Tab {
        id: String,
    },
    CloseTab,
}

pub struct Browser {
    installed: Vec<(&'static str, PathBuf)>,
    dir: PathBuf,
    selected: usize,
    target: String,
}

fn find(name: &str) -> Option<PathBuf> {
    let custom = env::var_os(format!("TABPILOT_{}", name.to_uppercase())).map(PathBuf::from);
    if let Some(p) = custom.filter(|p| p.is_file()) {
        return Some(p);
    }
    #[cfg(windows)]
    {
        use winreg::{
            RegKey,
            enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
        };
        let rel = if name == "Brave" {
            "BraveSoftware/Brave-Browser/Application/brave.exe"
        } else {
            "Google/Chrome/Application/chrome.exe"
        };
        for root in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(p) = env::var_os(root)
                .map(|d| PathBuf::from(d).join(rel))
                .filter(|p| p.is_file())
            {
                return Some(p);
            }
        }
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            if let Ok(k) = RegKey::predef(hive).open_subkey(format!(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{name}.exe"
            )) && let Ok(v) = k.get_value::<String, _>("")
            {
                let p = PathBuf::from(v.trim_matches('"'));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let bin = if name == "Brave" {
            "brave-browser"
        } else {
            "google-chrome"
        };
        env::split_paths(&env::var_os("PATH")?)
            .map(|p| p.join(bin))
            .find(|p| p.is_file())
    }
}
fn link(input: &str) -> Result<String> {
    let s = input.trim();
    ensure!(
        !s.is_empty() && s.len() <= 8192 && !s.chars().any(|c| c.is_control() || c == '\\'),
        "badLink"
    );
    let explicit = s.contains("://");
    let u = if explicit {
        Url::parse(s)
    } else {
        Url::parse(&format!("https://{s}"))
    }
    .context("badLink")?;
    ensure!(
        matches!(u.scheme(), "http" | "https")
            && u.host().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && (explicit || u.host_str().unwrap_or("").contains('.')),
        "badLink"
    );
    Ok(u.into())
}

fn launch(path: &Path, dir: &Path) -> Result<Cdp> {
    if let Ok(c) = Cdp::connect(dir) {
        return Ok(c);
    }
    fs::create_dir_all(dir)?;
    let mut p = Process::new(path);
    p.arg(format!("--user-data-dir={}", dir.display())).args([
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-mode",
        "--disable-session-crashed-bubble",
        "--remote-debugging-port=0",
        "--start-maximized",
        "--new-window",
    ]);
    if env::var_os("TABPILOT_HEADLESS").is_some() {
        p.arg("--headless=new").arg("--window-size=1280,720");
    }
    let mut child = p
        .arg("about:blank")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("launchFailed")?;
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(100));
        if let Ok(c) = Cdp::connect(dir) {
            return Ok(c);
        }
        if child.try_wait()?.is_some() {
            break;
        }
    }
    bail!("noReply")
}

impl Browser {
    pub fn data_dir() -> PathBuf {
        env::var_os("TABPILOT_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(
                    env::var_os("LOCALAPPDATA")
                        .or_else(|| env::var_os("HOME"))
                        .unwrap_or_default(),
                )
                .join("TabPilot")
            })
    }
    pub fn new() -> Result<Self> {
        let dir = Self::data_dir();
        fs::create_dir_all(&dir)?;
        let installed: Vec<_> = ["Brave", "Chrome"]
            .into_iter()
            .filter_map(|n| Some((n, find(n)?)))
            .collect();
        ensure!(
            !installed.is_empty(),
            "Install Brave or Google Chrome to use TabPilot."
        );
        let saved = fs::read_to_string(dir.join("browser.txt")).unwrap_or_default();
        let selected = installed.iter().position(|(n, _)| *n == saved).unwrap_or(0);
        Ok(Self {
            installed,
            selected,
            dir,
            target: String::new(),
        })
    }
    pub fn selected(&self) -> &str {
        self.installed[self.selected].0
    }
    fn profile(&self) -> PathBuf {
        self.dir.join(self.selected())
    }
    pub fn prefs(&self) -> Value {
        json!({"selected":self.selected(),"available":self.installed.iter().map(|(n,_)|n).collect::<Vec<_>>()})
    }
    pub fn select(&mut self, name: &str) -> bool {
        let Some(i) = self.installed.iter().position(|(n, _)| *n == name) else {
            return false;
        };
        if i != self.selected {
            self.close();
            self.selected = i;
            let _ = fs::write(self.dir.join("browser.txt"), name);
        }
        true
    }
    pub fn close(&mut self) {
        if !self.target.is_empty()
            && let Ok(mut c) = Cdp::connect(&self.profile())
        {
            let _ = c.root("Browser.close", json!({}));
        }
        self.target.clear();
    }
    pub fn run(&mut self, cmd: Command) -> Result<Value> {
        use Command::*;
        let opening = if let Open { url } = &cmd {
            Some(link(url)?)
        } else {
            None
        };
        let mut c = if opening.is_some() {
            launch(&self.installed[self.selected].1, &self.profile())?
        } else if !self.target.is_empty()
            && let Ok(c) = Cdp::connect(&self.profile())
        {
            c
        } else {
            if matches!(cmd, State) {
                return Ok(json!({}));
            }
            bail!("openFirst")
        };
        let res = c.root("Target.getTargets", json!({}))?;
        let tabs: Vec<_> = res["targetInfos"]
            .as_array()
            .context("noTabs")?
            .iter()
            .filter(|t| t["type"] == "page" && t["subtype"].is_null())
            .filter_map(|t| {
                let url = Url::parse(t["url"].as_str()?).ok()?;
                if !matches!(url.scheme(), "https" | "http") && url.as_str() != "about:blank" {
                    return None;
                }
                let title = t["title"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(180)
                    .collect::<String>();
                Some(json!({"id":t["targetId"].as_str()?, "title":title, "host":url.host_str()}))
            })
            .collect();
        if let Tab { id } = &cmd {
            ensure!(tabs.iter().any(|t| t["id"] == *id), "closed");
            self.target = id.clone();
        }
        if !tabs.iter().any(|t| t["id"] == self.target) {
            if opening.is_some() {
                self.target = if let Some(blank) = tabs.iter().find(|t| t["host"].is_null()) {
                    blank["id"].as_str().unwrap().into()
                } else {
                    c.root("Target.createTarget", json!({"url":"about:blank"}))?["targetId"]
                        .as_str()
                        .context("tabFailed")?
                        .into()
                };
            } else if let Some(tab) = tabs.first() {
                self.target = tab["id"].as_str().unwrap().into()
            } else {
                return Ok(json!({}));
            }
        }
        if matches!(cmd, Tab { .. } | Open { .. }) {
            c.root("Target.activateTarget", json!({"targetId":self.target}))?;
        }
        let sid = c.attach(&self.target)?;
        let s = sid.as_str();
        let ok = json!({});
        match cmd {
            Open { .. } => {
                let nav = c.call(s, "Page.navigate", json!({"url":opening.unwrap()}))?;
                if nav["errorText"].is_string() {
                    bail!("siteFailed")
                }
                c.call(s, "Page.bringToFront", ok)?;
            }
            State => {
                let media = c.media(s, "state", 0.)?;
                return Ok(json!({"active":self.target,"tabs":tabs,"media":media}));
            }
            Toggle => return c.media(s, "toggle", 0.),
            Mute => return c.media(s, "mute", 0.),
            Skip => return c.media(s, "skip", 0.),
            Fullscreen => return c.media(s, "fullscreen", 0.),
            Tracks { id, kind, key } => {
                ensure!(id == self.target, "changed");
                return c.media(s, "tracks", json!({"kind":kind,"key":key}));
            }
            Volume { value } => return c.media(s, "volume", value.clamp(0., 1.)),
            Seek { value } => return c.media(s, "seek", value.clamp(-600., 600.)),
            Position { value } => return c.media(s, "position", value.max(0.)),
            Speed { value } => return c.media(s, "speed", value.clamp(0.25, 3.)),
            Screen => {
                let r = c.call(
                    s,
                    "Page.captureScreenshot",
                    json!({"format":"jpeg","quality":60,"optimizeForSpeed":true}),
                )?;
                return Ok(json!({"image":r["data"],"id":self.target}));
            }
            Click { id, x, y } => {
                ensure!(id == self.target, "changed");
                let m = c.call(s, "Page.getLayoutMetrics", ok)?;
                let v = &m["cssVisualViewport"];
                let x = x.clamp(0., 1.) * v["clientWidth"].as_f64().context("changed")?;
                let y = y.clamp(0., 1.) * v["clientHeight"].as_f64().context("changed")?;
                for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
                    c.call(
                        s,
                        "Input.dispatchMouseEvent",
                        json!({"type":kind,"x":x,"y":y,"button":"left","clickCount":1}),
                    )?;
                }
            }
            Scroll { value } => {
                c.call(s,"Input.dispatchMouseEvent",json!({"type":"mouseWheel","x":100,"y":100,"deltaX":0,"deltaY":value.clamp(-1600.,1600.)}))?;
            }
            Type { text } => {
                ensure!(text.len() <= 4096, "tooLong");
                c.call(s, "Input.insertText", json!({"text":text}))?;
            }
            Enter | Escape => {
                let (key, num) = if matches!(cmd, Enter) {
                    ("Enter", 13)
                } else {
                    ("Escape", 27)
                };
                for kind in ["keyDown", "keyUp"] {
                    let mut args =
                        json!({"type":kind,"key":key,"code":key,"windowsVirtualKeyCode":num});
                    if key == "Enter" && kind == "keyDown" {
                        args["text"] = "\r".into()
                    }
                    c.call(s, "Input.dispatchKeyEvent", args)?;
                }
            }
            Back | Forward => {
                let nav = c.call(s, "Page.getNavigationHistory", ok)?;
                let i = nav["currentIndex"].as_i64().unwrap_or(0)
                    + if matches!(cmd, Back) { -1 } else { 1 };
                let id = &nav["entries"][i as usize]["id"];
                ensure!(!id.is_null(), "history");
                c.call(s, "Page.navigateToHistoryEntry", json!({"entryId":id}))?;
            }
            Reload => {
                c.call(s, "Page.reload", ok)?;
            }
            Tab { .. } => {}
            CloseTab => {
                c.root("Target.closeTarget", json!({"targetId":self.target}))?;
            }
        }
        Ok(json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links() {
        assert_eq!(
            link(" example.com/test ").unwrap(),
            "https://example.com/test"
        );
        assert!(link("http://127.0.0.1:8000/movie").is_ok());
        for v in [
            "",
            "chrome://settings",
            "--help",
            "file:///c:/",
            "javascript:alert(1)",
            "data:text/html,test",
            "https://u:p@site.com",
            "ftp://site.com",
        ] {
            assert!(link(v).is_err(), "{v}")
        }
    }
}
