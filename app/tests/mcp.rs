//! `hwacha mcp` end to end: the real binary as a child process, JSON-RPC over its stdin/stdout.
use hwacha_engine::serde_json::{self, json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

const ANT: &str = "J1: X0 -> S1; k1*X0; J2: S1 -> ; k2*S1; k1 = 0.5; k2 = 0.2; X0 = 10; S1 = 0; const X0";
/// dx/dt = k + x − x³: folds at k = ±2/(3√3)
const CUBIC: &str = "J1: -> x; k + x - x^3\nk = 0; x = 1.5\n";

struct Mcp { child: Child, stdin: ChildStdin, lines: Receiver<String>, notes: Vec<Value> }

impl Mcp {
    fn send(&mut self, v: Value) { writeln!(self.stdin, "{v}").unwrap(); self.stdin.flush().unwrap(); }
    fn rpc(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        self.reply(id)
    }
    fn reply(&mut self, id: u64) -> Value {
        loop {
            let m: Value = serde_json::from_str(&self.lines.recv_timeout(Duration::from_secs(120)).unwrap()).unwrap();
            if m.get("method").is_some() { self.notes.push(m); continue; }
            assert_eq!(m["id"], id, "{m}");
            return m;
        }
    }
    /// tools/call -> (isError, structuredContent or text)
    fn tool(&mut self, id: u64, name: &str, args: Value) -> (bool, Value) {
        let r = self.rpc(id, "tools/call", json!({"name": name, "arguments": args}))["result"].clone();
        let body = r.get("structuredContent").cloned().unwrap_or_else(|| r["content"][0]["text"].clone());
        (r["isError"].as_bool().unwrap(), body)
    }
    fn ok(&mut self, id: u64, name: &str, args: Value) -> Value {
        let (err, v) = self.tool(id, name, args);
        assert!(!err, "{name}: {v}");
        v
    }
}

#[test]
fn mcp_over_stdio() {
    let root = std::env::temp_dir().join(format!("hwacha-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_hwacha")).args(["mcp", "--root"]).arg(&root)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let (stdin, stdout) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let (tx, lines) = channel();
    std::thread::spawn(move || for l in BufReader::new(stdout).lines() { if tx.send(l.unwrap()).is_err() { break } });
    let mut m = Mcp { child, stdin, lines, notes: vec![] };

    let init = m.rpc(1, "initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}));
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    m.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    assert_eq!(m.rpc(2, "ping", json!({}))["result"], json!({}));

    let tools = m.rpc(3, "tools/list", json!({}))["result"]["tools"].as_array().unwrap().clone();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for n in ["load_model", "simulate", "steady_state", "mca", "parameter_scan", "val_run_all", "bifurcation_run", "model_info", "export_sbml"] {
        assert!(names.contains(&n), "{n} missing: {names:?}");
    }
    assert!(!names.iter().any(|n| n.starts_with("ai_") || n.starts_with("script") || n.starts_with("app_")), "{names:?}");
    for t in &tools { // a required argument the schema does not define makes the tool uncallable
        let s = &t["inputSchema"];
        assert_eq!(s["type"], "object");
        let props = s["properties"].as_object();
        for r in s["required"].as_array().into_iter().flatten() { assert!(props.is_some_and(|p| p.contains_key(r.as_str().unwrap())), "{t}"); }
    }

    // errors: no model loaded, unknown tool, path outside the root
    let (err, msg) = m.tool(4, "steady_state", json!({}));
    assert!(err && msg.as_str().unwrap().contains("No model loaded"), "{msg}");
    assert_eq!(m.rpc(5, "tools/call", json!({"name": "nope"}))["error"]["code"], -32602);
    let (err, msg) = m.tool(6, "load_model", json!({"path": "../../etc/hosts"}));
    assert!(err && msg.as_str().unwrap().contains("outside"), "{msg}");

    // S1(t) = 25 (1 - e^{-0.2 t}), steady state 25, C^{J2}_{J1} = 1
    assert_eq!(m.ok(7, "load_model", json!({"antimony": ANT}))["parameters"], json!({"k1": 0.5, "k2": 0.2}));
    let sim = m.ok(8, "simulate", json!({"end": 50, "points": 51, "selections": ["time", "S1"]}));
    assert_eq!(sim["columnNames"], json!(["time", "S1"]));
    let last = sim["rows"][50][1].as_f64().unwrap();
    assert!((last - 25.0 * (1.0 - (-10f64).exp())).abs() < 1e-3, "{last}");
    let big = m.ok(9, "simulate", json!({"end": 50, "points": 10001}));
    assert_eq!(big["rows"].as_array().unwrap().len(), 2000);
    assert_eq!(big["rows"][1999][0], 50.0);
    assert!(big["note"].as_str().unwrap().contains("Downsampled from 10001"));
    let ss = m.ok(10, "steady_state", json!({}));
    assert!((ss["concentrations"][0]["value"].as_f64().unwrap() - 25.0).abs() < 1e-6, "{ss}");
    let fcc = &m.ok(11, "mca", json!({}))["fluxControl"];
    let (r, c) = (fcc["rows"].as_array().unwrap().iter().position(|x| x == "J2").unwrap(), fcc["columns"].as_array().unwrap().iter().position(|x| x == "J1").unwrap());
    assert!((fcc["values"][r][c].as_f64().unwrap() - 1.0).abs() < 1e-4, "{fcc}");
    let r = m.rpc(12, "tools/call", json!({"name": "parameter_scan", "arguments": {"parameter": "k2", "values": [0.2, 0.5]}, "_meta": {"progressToken": "scan"}}));
    let s1: Vec<f64> = r["result"]["structuredContent"]["results"].as_array().unwrap().iter().map(|x| x["concentrations"]["S1"].as_f64().unwrap()).collect();
    assert!((s1[0] - 25.0).abs() < 1e-6 && (s1[1] - 10.0).abs() < 1e-6, "{s1:?}");
    assert!(m.notes.iter().any(|n| n["method"] == "notifications/progress" && n["params"]["progressToken"] == "scan"));

    // validation: one tool through val.runAll
    let v = m.ok(13, "val_run_all", json!({"tools": ["structure"]}));
    assert_eq!(v["reports"][0]["tool"], "structure", "{v}");
    assert!(v["reports"][0]["verdict"].is_string());

    // proposals never change the loaded model; files only with write:true, under the root
    let p = m.ok(14, "propose_parameter_update", json!({"parameters": {"k1": 0.75}}));
    assert!(p["antimony"].as_str().unwrap().contains("k1 = 0.75") && p.get("written").is_none());
    assert_eq!(m.ok(15, "get_model", json!({}))["antimony"], ANT);
    m.ok(16, "propose_parameter_update", json!({"parameters": {"k1": 0.75}, "write": true}));
    assert!(root.join("model_proposed.ant").exists());

    // cancel: a long time-course scan stops early and returns the points done. No sleep before the cancel:
    // how many points fit in a fixed wait depends on the machine, and a fast one fills the reply size cap first.
    let scan = json!({"parameter": "k2", "start": 0.1, "stop": 1, "steps": 1000, "mode": "time_course", "points": 20000, "end": 1000});
    m.send(json!({"jsonrpc": "2.0", "id": 17, "method": "tools/call", "params": {"name": "parameter_scan", "arguments": scan}}));
    assert_eq!(m.rpc(18, "ping", json!({}))["result"], json!({})); // answered while the scan runs
    m.send(json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 17}}));
    let r = m.reply(17)["result"]["structuredContent"].clone();
    assert_eq!(r["cancelled"], true, "{}", r["note"]);
    assert!(r["results"].as_array().unwrap().len() < 1000);

    // the same scan left to run stops at the reply size cap with the points done, not an error
    let r = m.ok(22, "parameter_scan", scan);
    assert_eq!(r["truncated"], true, "{}", r["note"]);
    let n = r["results"].as_array().unwrap().len();
    assert!(n > 0 && n < 1000 && r["note"].as_str().unwrap().contains(&format!("after {n} of 1000")), "{}", r["note"]);

    // bifurcation: folds of the cubic at |k| = 2/(3√3)
    m.ok(19, "load_model", json!({"antimony": CUBIC}));
    let b = m.ok(20, "bifurcation_run", json!({"parameter": "k", "min": -1, "max": 1}));
    let folds: Vec<f64> = b["special"].as_array().unwrap().iter().filter(|s| s["kind"] == "fold").map(|s| s["p"].as_f64().unwrap().abs()).collect();
    assert_eq!(folds.len(), 2, "{}", b["special"]);
    for k in folds { assert!((k - 2.0 / (3.0 * 3f64.sqrt())).abs() < 1e-8, "{k}"); }

    assert_eq!(m.rpc(21, "initialize", json!({"protocolVersion": "2099-01-01"}))["result"]["protocolVersion"], "2025-06-18");
    drop(m.stdin);
    assert!(m.child.wait().unwrap().success());
    let _ = std::fs::remove_dir_all(&root);
}
