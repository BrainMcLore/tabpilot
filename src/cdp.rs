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
    fn eval(&mut self, session: &str, id: i64, action: &str, value: &Value) -> Result<Value> {
        let expr = format!(
            "({})({}, {}, {}, {})",
            include_str!("../web/media.js"),
            json!(action),
            value,
            if action == "tracks" {
                include_str!("../web/tracks.js")
            } else {
                "null"
            },
            if action == "tracks" && value["kind"] == "quality" {
                include_str!("../web/quality.js")
            } else {
                "null"
            }
        );
        let res = self.call(
            session,
            "Runtime.evaluate",
            json!({"contextId":id,"expression":expr,
            "returnByValue":true,"awaitPromise":true,"timeout":if action=="tracks" {2000} else {900},"userGesture":action!="state","silent":true}),
        )?;
        ensure!(res["result"]["value"].is_object(), "playerLoading");
        Ok(res["result"]["value"].clone())
    }
    pub fn media(&mut self, session: &str, action: &str, value: impl Into<Value>) -> Result<Value> {
        let value = value.into();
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
        let mut main = None;
        let mut shells = vec![];
        let mut top = -1.;
        let mut skip = false;
        for (s, id) in self.contexts.clone().into_iter().take(48) {
            let Ok(state) = self.eval(&s, id, "state", &Value::Null) else {
                continue;
            };
            if state["main"] == true {
                main = Some((s.clone(), id, state["full"] == true));
            }
            if state["shell"] == true {
                shells.push((s.clone(), id));
            }
            if state["skip"] == true {
                skip = true;
                if action == "skip" {
                    return self.eval(&s, id, action, &value);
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
        // Film sites often put the dubbing selector outside a cross-origin
        // player. Consult both documents, never unrelated advertising frames.
        if action == "tracks" {
            let mut scopes = vec![];
            if let Some((s, id, _)) = &best {
                scopes.push((s, *id));
            } else if value["kind"] == "quality" && shells.len() == 1 {
                let (s, id) = &shells[0];
                scopes.push((s, *id));
            }
            if let Some((s, id, _)) = &main
                && !scopes.iter().any(|(other, n)| *other == s && *n == *id)
            {
                scopes.push((s, *id));
            }
            let mut options = vec![];
            for (s, id) in scopes {
                let found = self.eval(s, id, action, &value)?;
                if found["changed"] == true || found["error"].is_string() {
                    return Ok(found);
                }
                if let Some(list) = found["items"].as_array() {
                    options.extend(list.iter().take(64).cloned());
                    if value["kind"] == "quality" && !options.is_empty() {
                        break;
                    }
                }
            }
            ensure!(value["key"].is_null(), "tracksChanged");
            return Ok(json!({"items":options}));
        }
        let full = main.as_ref().is_some_and(|(_, _, f)| *f);
        if action == "fullscreen"
            && let Some((s, id, true)) = &main
        {
            return self.eval(s, *id, "exitFull", &Value::Null);
        }
        if let Some((s, id, mut state)) = best {
            if action != "state" {
                state = self.eval(&s, id, action, &value)?
            }
            state["full"] = (full || state["full"] == true).into();
            state["skip"] = skip.into();
            return Ok(state);
        }
        if action == "state" {
            return Ok(json!({"skip":skip,"full":full}));
        }
        bail!("noPlayer")
    }
}
