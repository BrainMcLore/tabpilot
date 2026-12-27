//! One short-lived CDP connection per operation. Sessions and execution
//! context IDs are valid only on that socket, including cross-site frames.
use anyhow::{Result, anyhow, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    net::{Ipv4Addr, TcpStream},
    path::Path,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket, client};

pub struct Cdp {
    ws: WebSocket<TcpStream>,
    id: u32,
    deadline: Instant,
    frames: Vec<String>,
    contexts: Vec<(String, i64)>,
}

impl Cdp {
    pub fn connect(dir: &Path) -> Result<Self> {
        let file = fs::read_to_string(dir.join("DevToolsActivePort"))?;
        let mut lines = file.lines();
        let port: u16 = lines.next().unwrap_or("").parse()?;
        let path = lines.next().unwrap_or("");
        ensure!(
            path.starts_with("/devtools/browser/"),
            "Invalid browser endpoint"
        );
        let s = TcpStream::connect_timeout(
            &(Ipv4Addr::LOCALHOST, port).into(),
            Duration::from_millis(400),
        )?;
        s.set_nodelay(true)?;
        s.set_read_timeout(Some(Duration::from_secs(3)))?;
        s.set_write_timeout(Some(Duration::from_secs(2)))?;
        let (ws, _) = client(format!("ws://127.0.0.1:{port}{path}"), s)?;
        Ok(Self {
            ws,
            id: 0,
            deadline: Instant::now() + Duration::from_secs(7),
            frames: vec![],
            contexts: vec![],
        })
    }
    pub fn call(&mut self, session: &str, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        let mut msg = json!({"id":self.id,"method":method,"params":params});
        if !session.is_empty() {
            msg["sessionId"] = session.into()
        }
        self.ws.send(Message::Text(msg.to_string().into()))?;
        loop {
            ensure!(Instant::now() < self.deadline, "timeout");
            let Message::Text(s) = self.ws.read()? else {
                continue;
            };
            let mut r: Value = serde_json::from_str(&s)?;
            if r["id"] == self.id {
                if let Some(e) = r["error"]["message"].as_str() {
                    bail!("{method}: {e}")
                }
                return Ok(r["result"].take());
            }
            let p = &r["params"];
            match r["method"].as_str() {
                Some("Target.attachedToTarget") if p["targetInfo"]["type"] == "iframe" => {
                    if let Some(id) = p["sessionId"].as_str() {
                        self.frames.push(id.into())
                    }
                }
                Some("Runtime.executionContextCreated")
                    if p["context"]["auxData"]["isDefault"] == true =>
                {
                    if let (Some(s), Some(i)) =
                        (r["sessionId"].as_str(), p["context"]["id"].as_i64())
                    {
                        self.contexts.push((s.into(), i));
                    }
                }
                _ => {}
            }
        }
    }
    pub fn root(&mut self, method: &str, params: Value) -> Result<Value> {
        self.call("", method, params)
    }
    pub fn attach(&mut self, target: &str) -> Result<String> {
        self.root(
            "Target.attachToTarget",
            json!({"targetId":target,"flatten":true}),
        )?["sessionId"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| anyhow!("closed"))
    }
    fn eval(&mut self, session: &str, id: i64, action: &str, value: f64) -> Result<Value> {
        let expr = format!(
            "({})({}, {})",
            include_str!("../web/media.js"),
            json!(action),
            json!(value)
        );
        let res = self.call(
            session,
            "Runtime.evaluate",
            json!({"contextId":id,"expression":expr,
            "returnByValue":true,"awaitPromise":true,"timeout":900,"userGesture":action!="state","silent":true}),
        )?;
        ensure!(res["result"]["value"].is_object(), "playerLoading");
        Ok(res["result"]["value"].clone())
    }
    pub fn media(&mut self, session: &str, action: &str, value: f64) -> Result<Value> {
        self.frames.push(session.into());
        let mut i = 0;
        while i < self.frames.len().min(24) {
            let sid = self.frames[i].clone();
            i += 1;
            let _ = self.call(
                &sid,
                "Target.setAutoAttach",
                json!({
                    "autoAttach":true, "waitForDebuggerOnStart":false,
                    "flatten":true, "filter":[{"type":"iframe"}]
                }),
            );
            let _ = self.call(&sid, "Runtime.enable", json!({}));
        }
        let mut best = None;
        let mut top = -1.;
        let mut skip = false;
        for (s, id) in self.contexts.clone().into_iter().take(48) {
            let Ok(state) = self.eval(&s, id, "state", 0.) else {
                continue;
            };
            if state["skip"] == true {
                skip = true;
                if action == "skip" {
                    return self.eval(&s, id, action, value);
                }
            }
            let score = state["score"].as_f64().unwrap_or(-1.);
            if score > top {
                top = score;
                best = Some((s, id, state));
            }
        }
        if action == "skip" {
            bail!("noSkip")
        }
        if let Some((s, id, mut state)) = best {
            if action != "state" {
                state = self.eval(&s, id, action, value)?
            }
            state["skip"] = skip.into();
            return Ok(state);
        }
        if action == "state" {
            return Ok(json!({"skip":skip}));
        }
        bail!("noPlayer")
    }
}
