//! The Assistant tab end to end: the real window and engine, a fake Anthropic endpoint on 127.0.0.1
//! (no network, no real key). Snapshots: `UPDATE_SNAPSHOTS=true cargo test --test ai`.
use egui_kittest::kittest::Queryable as _;
use egui_kittest::{Harness, SnapshotOptions};
use hwacha::HwachaApp;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

const ANT: &str = "model decay\n  J1: S1 -> S2; k1*S1\n  S1 = 10; S2 = 0\n  k1 = 0.1\nend\n";

/// Streams a reply with an Antimony proposal as server-sent events, in several chunks.
fn fake_anthropic() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let (mut buf, mut got) = (vec![0u8; 1 << 20], 0);
        loop {
            got += s.read(&mut buf[got..]).unwrap();
            let t = String::from_utf8_lossy(&buf[..got]);
            if let Some(h) = t.find("\r\n\r\n") {
                let len: usize = t[..h].lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
                if got >= h + 4 + len { break; }
            }
        }
        write!(s, "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n").unwrap();
        for r in ["Raising k1 doubles the first-order rate of J1, so S1 decays ", "twice as fast and S2 fills sooner.\n\n",
                  "```antimony\nmodel decay\n  J1: S1 -> S2; k1*S1\n  S1 = 10; S2 = 0\n  k1 = 0.2\nend\n```\n\n",
                  "Changed: k1 from 0.1 to 0.2. I have not simulated this; run the time course to see it.\n\n",
                  "```text\nhalf-life = ln(2) / k1\n```"] {
            let ev = format!("{{\"type\":\"content_block_delta\",\"delta\":{{\"type\":\"text_delta\",\"text\":{r:?}}}}}");
            write!(s, "data: {ev}\n\n").unwrap();
            s.flush().unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    url
}

fn wait(h: &mut Harness<'_, HwachaApp>, what: &str, done: impl Fn(&Harness<'_, HwachaApp>) -> bool) {
    let t0 = Instant::now();
    while !done(h) {
        if t0.elapsed() > Duration::from_secs(30) {
            h.render().unwrap().save(std::env::temp_dir().join("assistant_timeout.png")).unwrap();
            panic!("timed out waiting for {what}");
        }
        h.step();
        std::thread::sleep(Duration::from_millis(20));
    }
    h.run_steps(3);
}

fn chat(light: bool, name: &str) {
    let dir = std::env::temp_dir().join(format!("hwacha-ai-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = HwachaApp::new(egui::Context::default(), Some(dir));
    app.set_light(light);
    let mut h = Harness::builder().with_size(egui::vec2(1360.0, 860.0)).with_pixels_per_point(1.0).wgpu()
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app);
    h.run_steps(4);
    h.state_mut().set_editor_text(ANT);
    h.run_steps(4);
    // View lists every workspace; its tab may sit in the tab strip's overflow menu at this window width
    h.get_by_label("View").click();
    h.run_steps(2);
    h.query_all_by_label("Assistant").last().unwrap().click();
    wait(&mut h, "providers", |h| h.query_all_by_label_contains("Detecting").next().is_none()
        && h.query_all_by_label("AI provider").next().is_some());
    h.query_all_by_label("AI provider").last().unwrap().click();
    h.run_steps(3);
    h.get_by_label_contains("Anthropic API").click();
    h.run_steps(3);
    h.get_by_label("Anthropic API key").click();
    h.get_by_label("Anthropic API key").type_text("test-key-not-real");
    h.get_by_label("Assistant settings").click();
    h.run_steps(3);
    h.run_steps(10); // the section animates open
    h.query_all_by_label("Base URL (optional)").last().unwrap().focus();
    h.run_steps(2);
    h.query_all_by_label("Base URL (optional)").last().unwrap().type_text(&fake_anthropic());
    h.run_steps(2);
    // Never let this test reach the real API.
    let url = h.query_all_by_label("Base URL (optional)").last().unwrap().value().unwrap_or_default();
    assert!(url.starts_with("http://127.0.0.1:"), "base URL not set: {url:?}");
    h.get_by_label("Assistant settings").click(); // close again, the snapshot shows the conversation
    h.run_steps(3);
    // the Model editor is on screen too: pick the composer by name
    h.get_by_label("Message to the assistant").click();
    h.get_by_label("Message to the assistant").type_text("Raise k1 to 0.2 and explain the effect");
    h.run_steps(2);
    h.get_by_label("Send").click();
    h.run_steps(2);
    h.get_by_label("Allow for this session").click_accesskit();
    wait(&mut h, "the reply", |h| h.query_by_label("Show diff").is_some());
    h.get_by_label("Show diff").click();
    h.run_steps(6);
    assert!(h.query_by_label_contains("k1 from 0.1 to 0.2").is_some());
    h.remove_cursor(); // a hovered transcript shows its scroll thumb
    h.run_steps(30); // and the thumb fades out over frames
    h.snapshot_options(name, &SnapshotOptions::new().max_failed_pixels(400));
    // Apply goes through the shell's proposal review; nothing changes before that.
    h.get_by_label("Apply to model").click();
    h.run_steps(4);
    assert_eq!(h.state().editor_text(), ANT);
}

#[test]
fn assistant_dark() { chat(false, "assistant_dark"); }

#[test]
fn assistant_light() { chat(true, "assistant_light"); }
