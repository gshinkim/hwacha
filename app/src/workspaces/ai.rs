//! Assistant tab: chat with the `ai.*` engine handlers (crate `hwacha-ai`, docs/SPEC.md section 15).
//!
//! Layout: conversation on the left (messages, then the composer pinned at the bottom), a settings
//! rail on the right (provider, keys, context, Skill router, Max Effort, Skills). Replies stream in as
//! `ai.chat` progress frames. A proposed model is a card with a line diff against the current model;
//! "Apply to model" goes through [`AppCtx::propose_model`], so nothing ever applies itself.
//! API keys live only in this struct (memory), as in the React app; they are never written anywhere.
use super::{AppCtx, Job, Workspace};
use elegance::{glyphs, Accent, BadgeTone, Badge, Button, Callout, CalloutTone, Card, Checkbox,
               CollapsingSection, ProgressBar, Select, Spinner, Switch, TextArea, TextInput};
use hwacha_engine::serde_json::{json, Value};

pub struct Assistant {
    providers: Option<Value>,
    providers_error: Option<String>,
    providers_job: Option<Job>,
    provider: String,
    anthropic_key: String,
    openai_key: String,
    model: String,
    base_url: String,
    include_model: bool,
    router_on: bool,
    router: String,
    jev_key: String,
    auto_load: bool,
    max_effort: bool,
    runtime: Option<Value>,
    runtime_job: Option<Job>,
    test: Option<Result<Value, String>>,
    test_job: Option<Job>,
    install_job: Option<Job>,
    install_progress: (u64, u64),
    install_error: Option<String>,
    consented: Vec<String>,
    asking_consent: bool,
    messages: Vec<Msg>,
    input: String,
    chat: Option<Job>,
    session: Option<(String, String, Vec<String>)>,
    conversation: String,
}

impl Default for Assistant {
    fn default() -> Self {
        Assistant {
            providers: None, providers_error: None, providers_job: None, provider: String::new(),
            anthropic_key: String::new(), openai_key: String::new(), model: String::new(), base_url: String::new(),
            include_model: true, router_on: false, router: "layla".into(), jev_key: String::new(), auto_load: false,
            max_effort: false, runtime: None, runtime_job: None, test: None, test_job: None, install_job: None,
            install_progress: (0, 0), install_error: None, consented: vec![], asking_consent: false, messages: vec![],
            input: String::new(), chat: None, session: None, conversation: new_conversation_id(),
        }
    }
}

#[derive(Default)]
struct Msg {
    user: bool,
    text: String,
    proposals: Vec<ProposalCard>,
    /// Live status while the reply is being produced.
    phase: Option<String>,
    skills: Option<Value>,
    error: Option<String>,
    stopped: bool,
}

struct ProposalCard {
    text: String,
    source: Option<String>,
    show_diff: bool,
    state: Option<&'static str>,
    /// (model text the diff was computed against, diff lines)
    diff: Option<(String, Vec<(char, String)>)>,
}

fn new_conversation_id() -> String {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("chat{n:x}")
}

/// A registry call on a worker thread without loading the editor model first (the assistant must work
/// on a model that does not parse; it gets the text in the payload instead).
fn call(ctx: &AppCtx, name: &'static str, payload: Value) -> Job {
    let reg = ctx.runner.registry.clone();
    ctx.runner.spawn(move |c| reg.call(name, c, &payload))
}

impl Workspace for Assistant {
    fn name(&self) -> &'static str { "assistant" }
    fn tab_label(&self) -> &str { "Assistant" }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) {
        self.poll(ctx);
        let p = ctx.theme().palette.clone();
        let max_head = ui.available_height() * 0.5;
        egui::Panel::top("ai_head").resizable(false).frame(egui::Frame::NONE.fill(p.card).inner_margin(egui::Margin::symmetric(16, 12)))
            .show(ui, |ui| self.settings(ui, ctx, max_head));
        egui::Panel::bottom("ai_composer").resizable(false).frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 12)))
            .show(ui, |ui| self.composer(ui, ctx));
        egui::CentralPanel::no_frame().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 14)).show(ui, |ui| {
                    ui.set_max_width(ui.available_width().min(760.0)); // readable measure
                    self.conversation(ui, ctx);
                });
            });
        });
    }
}

impl Assistant {
    // ---------------------------------------------------------------- background jobs

    fn poll(&mut self, ctx: &AppCtx) {
        if self.providers.is_none() && self.providers_job.is_none() && self.providers_error.is_none() {
            self.providers_job = Some(call(ctx, "ai.providers", json!({})));
        }
        if let Some(r) = self.providers_job.as_mut().and_then(Job::take) {
            self.providers_job = None;
            match r { Ok(v) => self.providers = Some(v), Err(e) => self.providers_error = Some(e) }
            if !self.provider_ids().contains(&self.provider) { self.provider = self.default_provider(); }
        }
        if let Some(r) = self.runtime_job.as_mut().and_then(Job::take) {
            self.runtime_job = None;
            self.runtime = r.ok();
        }
        if let Some(r) = self.test_job.as_mut().and_then(Job::take) {
            self.test_job = None;
            self.test = Some(r);
        }
        if let Some(job) = &mut self.install_job {
            for f in job.progress.try_iter() {
                self.install_progress = (f["done"].as_u64().unwrap_or(0), f["total"].as_u64().unwrap_or(0));
            }
            if let Some(r) = job.take() {
                self.install_job = None;
                self.install_error = r.err();
                self.runtime_job = Some(call(ctx, "ai.skills", json!({})));
            }
        }
        let Some(job) = &mut self.chat else { return };
        let Some(msg) = self.messages.last_mut() else { return };
        for f in job.progress.try_iter() {
            if let Some(d) = f["delta"].as_str() {
                msg.text.push_str(d);
                msg.phase = Some("Writing".into());
            } else if let Some(ph) = f["phase"].as_str() {
                msg.phase = Some(format!("Max Effort: {ph}"));
            } else if f.get("router").is_some() {
                msg.skills = Some(f["router"].clone());
                msg.phase = Some("Waiting for the provider".into());
            }
        }
        let Some(r) = job.take() else { return };
        self.chat = None;
        msg.phase = None;
        match r {
            Ok(v) => {
                msg.text = v["text"].as_str().unwrap_or(&msg.text).to_string();
                msg.stopped = v["cancelled"] == true;
                msg.proposals = v["proposals"].as_array().into_iter().flatten().map(|p| ProposalCard {
                    text: p["content"].as_str().unwrap_or("").into(), source: p["source"].as_str().map(String::from),
                    show_diff: false, state: None, diff: None,
                }).collect();
                if let Some(s) = v["session"].as_str() {
                    let mut loaded = self.session.as_ref().filter(|(p, ..)| *p == self.provider).map(|s| s.2.clone()).unwrap_or_default();
                    loaded.extend(v["skills"]["auto"].as_array().into_iter().flatten().filter_map(|a| a[0].as_str().map(String::from)));
                    self.session = Some((self.provider.clone(), s.into(), loaded));
                }
            }
            Err(e) => msg.error = Some(e),
        }
    }

    // ---------------------------------------------------------------- providers

    fn provider_list(&self) -> Vec<&Value> {
        self.providers.as_ref().and_then(|v| v["providers"].as_array()).map(|a| a.iter().collect()).unwrap_or_default()
    }
    fn provider_ids(&self) -> Vec<String> {
        self.provider_list().iter().filter_map(|p| p["id"].as_str().map(String::from)).collect()
    }
    fn available(&self, p: &Value) -> bool {
        match p["id"].as_str() {
            Some("anthropic-key") => !self.anthropic_key.trim().is_empty(),
            Some("openai-key") => !self.openai_key.trim().is_empty(),
            _ => p["available"] == true,
        }
    }
    fn default_provider(&self) -> String {
        let list = self.provider_list();
        list.iter().find(|p| self.available(p)).or(list.first()).and_then(|p| p["id"].as_str()).unwrap_or("").into()
    }
    fn current(&self) -> Option<&Value> { self.provider_list().into_iter().find(|p| p["id"] == self.provider.as_str()) }
    fn provider_name(&self) -> String { self.current().and_then(|p| p["name"].as_str()).unwrap_or("the provider").into() }
    fn key(&mut self) -> Option<&mut String> {
        match self.provider.as_str() { "anthropic-key" => Some(&mut self.anthropic_key), "openai-key" => Some(&mut self.openai_key), _ => None }
    }

    /// Why sending is impossible right now, in the user's terms.
    fn blocked(&self) -> Option<String> {
        if let Some(e) = &self.providers_error { return Some(format!("The AI providers could not be listed: {e}")); }
        let Some(p) = self.current() else {
            return Some(if self.providers_job.is_some() { "Detecting AI providers.".into() } else { "No AI provider found.".into() });
        };
        if matches!(self.provider.as_str(), "anthropic-key" | "openai-key") && !self.available(p) {
            return Some("Enter an API key above.".into());
        }
        (!self.available(p)).then(|| p["detail"].as_str().unwrap_or("This provider is unavailable.").to_string())
    }

    fn router_cfg(&self) -> Value {
        let jev = self.router == "jev";
        json!({"enabled": self.router_on && (!jev || !self.jev_key.trim().is_empty()), "provider": self.router,
               "auto": self.auto_load, "key": if jev && self.router_on { json!(self.jev_key.trim()) } else { Value::Null }})
    }

    // ---------------------------------------------------------------- sending

    fn send(&mut self, ctx: &AppCtx) {
        let text = self.input.trim().to_string();
        if text.is_empty() || self.chat.is_some() || self.blocked().is_some() { return; }
        if !self.consented.contains(&self.provider) { self.asking_consent = true; return; }
        self.asking_consent = false;
        self.input.clear();
        self.messages.push(Msg { user: true, text, ..Msg::default() });
        let history: Vec<Value> = self.messages.iter().filter(|m| !m.text.is_empty())
            .map(|m| json!({"role": if m.user { "user" } else { "assistant" }, "content": m.text})).collect();
        let mut payload = json!({
            "provider": self.provider, "messages": history, "conversationId": self.conversation,
            "context": {"antimony": if self.include_model { ctx.antimony() } else { "" }},
            "router": self.router_cfg(), "maxEffort": self.max_effort,
        });
        let nonempty = |s: &str| (!s.trim().is_empty()).then(|| json!(s.trim()));
        let key = match self.provider.as_str() { "anthropic-key" => nonempty(&self.anthropic_key), "openai-key" => nonempty(&self.openai_key), _ => None };
        for (k, v) in [("apiKey", key), ("model", nonempty(&self.model)), ("baseUrl", nonempty(&self.base_url))] {
            if let Some(v) = v { payload[k] = v; }
        }
        if let Some((p, session, loaded)) = &self.session {
            if *p == self.provider { payload["session"] = json!(session); payload["loadedSkills"] = json!(loaded); }
        }
        let first = if self.router_cfg()["enabled"] == true { "Choosing Skills" } else { "Waiting for the provider" };
        self.messages.push(Msg { phase: Some(first.into()), ..Msg::default() });
        self.chat = Some(call(ctx, "ai.chat", payload));
    }

    fn reset(&mut self) {
        if let Some(j) = &self.chat { j.cancel(); }
        self.chat = None;
        self.messages.clear();
        self.session = None;
        self.asking_consent = false;
        self.conversation = new_conversation_id();
    }

    // ---------------------------------------------------------------- conversation

    fn conversation(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) {
        let p = ctx.theme().palette.clone();
        if self.messages.is_empty() {
            ui.add_space(24.0);
            ui.label(egui::RichText::new("Ask about the model, or ask for a change.").size(16.0).color(p.text));
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Changes come back as a proposed model with a diff. Nothing is applied until you apply it.")
                .color(p.text_muted));
            return;
        }
        let running = self.chat.as_ref().map(|j| j.elapsed().as_secs());
        let n = self.messages.len();
        for (i, m) in self.messages.iter_mut().enumerate() {
            ui.add_space(if i == 0 { 0.0 } else { 14.0 });
            if m.user {
                egui::Frame::NONE.fill(p.input_bg).corner_radius(8).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new("You").small().color(p.text_faint));
                    ui.label(egui::RichText::new(&m.text).color(p.text));
                });
                continue;
            }
            ui.label(egui::RichText::new("Assistant").small().color(p.text_faint));
            if let Some(s) = &m.skills { skills_line(ui, s, &p); }
            rich_text(ui, &m.text, &p);
            if let (Some(ph), Some(secs), true) = (&m.phase, running, i + 1 == n) {
                ui.horizontal(|ui| {
                    ui.add(Spinner::new().size(14.0));
                    ui.label(egui::RichText::new(format!("{ph}  {secs} s")).color(p.text_muted));
                });
            }
            if m.stopped { ui.label(egui::RichText::new("Stopped.").italics().color(p.text_muted)); }
            if let Some(e) = &m.error {
                Callout::new(CalloutTone::Danger).title("The assistant could not answer").body(e.as_str()).multiline().tinted().show(ui, |_| {});
            }
            for card in m.proposals.iter_mut() {
                ui.add_space(8.0);
                proposal_card(ui, ctx, card, &p);
            }
        }
    }

    fn composer(&mut self, ui: &mut egui::Ui, ctx: &AppCtx) {
        let p = ctx.theme().palette.clone();
        if self.asking_consent {
            let name = self.provider_name();
            let body = if self.include_model {
                format!("Your message, the earlier messages and the current model text will be sent to {name}.")
            } else {
                format!("Your message and the earlier messages will be sent to {name}.")
            };
            let mut allow = false;
            Callout::new(CalloutTone::Warning).title("Send to this provider?").body(body).multiline().tinted().show(ui, |ui| {
                if ui.add(Button::new("Allow for this session").accent(Accent::Blue)).clicked() { allow = true; }
                if ui.add(Button::new("Cancel").outline()).clicked() { self.asking_consent = false; }
            });
            if allow { self.consented.push(self.provider.clone()); self.send(ctx); }
            ui.add_space(8.0);
        }
        let blocked = self.blocked();
        if let Some(b) = &blocked {
            ui.label(egui::RichText::new(b).color(p.text_muted));
            ui.add_space(4.0);
        }
        let send_keys = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        ui.add(TextArea::new(&mut self.input).hint("Ask about the model or request a change (Cmd/Ctrl+Enter sends)")
            .rows(3).desired_width(ui.available_width()).id_salt("ai_input")).accessible_name("Message to the assistant");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(Checkbox::new(&mut self.include_model, "Include current model"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(job) = &self.chat {
                    if crate::jobs::stop_clicked(&ui.add(Button::icon_text(glyphs::STOP, "Stop").outline().accent(Accent::Red))) { job.cancel(); }
                } else {
                    let ready = blocked.is_none() && !self.input.trim().is_empty();
                    let r = ui.add(Button::icon_text(glyphs::ARROW_UP, "Send").accent(Accent::Blue).enabled(ready));
                    if r.clicked() { self.send(ctx); }
                }
                if !self.messages.is_empty() && ui.add(Button::new("New chat").outline()).clicked() { self.reset(); }
            });
        });
        if send_keys { self.send(ctx); }
    }

    // ---------------------------------------------------------------- settings

    /// Provider row always visible; the rarely changed options behind "Assistant settings".
    fn settings(&mut self, ui: &mut egui::Ui, ctx: &AppCtx, max_height: f32) {
        let p = ctx.theme().palette.clone();
        let opts: Vec<(String, String)> = self.provider_list().iter().map(|v| {
            let name = v["name"].as_str().unwrap_or("").to_string();
            let label = if self.available(v) { name } else { format!("{name} (unavailable)") };
            (v["id"].as_str().unwrap_or("").to_string(), label)
        }).collect();
        ui.horizontal(|ui| {
            let r = ui.add(Select::new("ai_provider", &mut self.provider).label("AI provider").options(opts)
                .width((ui.available_width() - 40.0).max(120.0)).enabled(self.chat.is_none()));
            if r.changed() { self.model.clear(); }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                let r = ui.add(Button::icon(glyphs::REFRESH, "Rescan AI providers").outline()
                    .enabled(self.providers_job.is_none()));
                if r.clicked() {
                    self.providers_error = None;
                    self.providers_job = Some(call(ctx, "ai.providers", json!({})));
                }
            });
        });
        if self.providers_job.is_some() {
            ui.horizontal(|ui| { ui.add(Spinner::new().size(12.0)); ui.label(egui::RichText::new("Detecting providers").color(p.text_muted)); });
        } else if let Some(cur) = self.current() {
            let ok = self.available(cur);
            ui.horizontal_wrapped(|ui| {
                ui.add(Badge::new(if ok { "Ready" } else { "Unavailable" }, if ok { BadgeTone::Ok } else { BadgeTone::Neutral }));
                let keyed = ok && matches!(self.provider.as_str(), "anthropic-key" | "openai-key");
                let detail = if keyed { "Key entered. It stays in this window's memory only." } else { cur["detail"].as_str().unwrap_or("") };
                ui.label(egui::RichText::new(detail).small().color(p.text_muted));
            });
        }
        ui.add_space(10.0);
        match self.provider.as_str() {
            "anthropic-key" | "openai-key" => {
                let name = if self.provider == "openai-key" { "OpenAI API key" } else { "Anthropic API key" };
                if let Some(k) = self.key() {
                    // the visible label says "API key"; the field's own name says whose key, unlike the label text node
                    ui.add(TextInput::new(k).label("API key").password(true).revealable(true).id_salt("ai_key")).accessible_name(name);
                }
            }
            "local" => {
                let models: Vec<String> = self.current().map(|c| c["servers"].as_array().into_iter().flatten()
                    .flat_map(|s| s["models"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(String::from)))
                    .collect()).unwrap_or_default();
                if !models.is_empty() {
                    if !models.contains(&self.model) { self.model = models[0].clone(); }
                    ui.add(Select::strings("ai_local_model", &mut self.model, models).label("Model"));
                }
            }
            _ => {}
        }
        ui.add_space(6.0);
        CollapsingSection::new("ai_settings", "Assistant settings").show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(max_height).auto_shrink([false, true]).show(ui, |ui| self.advanced(ui, ctx));
        });
    }

    fn advanced(&mut self, ui: &mut egui::Ui, ctx: &AppCtx) {
        let p = ctx.theme().palette.clone();
        if matches!(self.provider.as_str(), "anthropic-key" | "openai-key") {
            let anthropic = self.provider == "anthropic-key";
            ui.add(TextInput::new(&mut self.model).label("Model")
                .hint(if anthropic { "claude-sonnet-5-5 (default)" } else { "gpt-4o (default)" }).id_salt("ai_model"));
            ui.add(TextInput::new(&mut self.base_url).label("Base URL (optional)")
                .hint(if anthropic { "https://api.anthropic.com/v1" } else { "https://api.openai.com/v1" }).id_salt("ai_base"));
            ui.add_space(12.0);
        }
        ui.label(egui::RichText::new("Skill router").strong().color(p.text));
        ui.add_space(4.0);
        ui.add(Switch::new(&mut self.router_on, "Recommend Skills"));
        ui.add(Select::new("ai_router", &mut self.router).label("Router")
            .options([("layla".to_string(), "Layla (on this computer)"), ("jev".to_string(), "Jev (hosted)")]));
        if self.router == "jev" {
            ui.add(TextInput::new(&mut self.jev_key).label("Jev API key").password(true).revealable(true).id_salt("ai_jev"));
            ui.label(egui::RichText::new("Jev at api.typesafe.ai receives up to 2,000 characters of your latest message, \
                loaded Skill names, recent message roles, whether a model is present, the step number and the Skill \
                descriptions. It never receives the model text or earlier messages.").small().color(p.text_muted));
        }
        ui.add(Switch::new(&mut self.auto_load, "Auto-load confident Skills"));
        let can_test = self.router == "layla" || !self.jev_key.trim().is_empty();
        let r = ui.add(Button::new("Test router").outline().enabled(can_test).loading(self.test_job.is_some()));
        if r.clicked() {
            self.test = None;
            let mut cfg = self.router_cfg();
            cfg["key"] = json!(self.jev_key.trim());
            self.test_job = Some(call(ctx, "ai.router_test", json!({"router": cfg})));
        }
        if let Some(t) = &self.test {
            let (ok, text) = match t {
                Ok(v) if v["ok"] == true => {
                    let mut ps: Vec<(String, f64)> = v["p"].as_object().into_iter().flatten().map(|(k, x)| (k.clone(), x.as_f64().unwrap_or(0.0))).collect();
                    ps.sort_by(|a, b| b.1.total_cmp(&a.1));
                    (true, format!("Responded in {} ms: {}", v["ms"], ps.iter().map(|(k, x)| format!("{k} {x:.2}")).collect::<Vec<_>>().join(", ")))
                }
                Ok(v) => (false, v["error"].as_str().unwrap_or("The router failed.").to_string()),
                Err(e) => (false, e.clone()),
            };
            ui.label(egui::RichText::new(text).small().color(if ok { p.success } else { p.danger }));
        }
        if self.runtime.is_none() && self.runtime_job.is_none() { self.runtime_job = Some(call(ctx, "ai.skills", json!({}))); }
        if self.router == "layla" {
            if let Some(l) = self.runtime.as_ref().map(|r| r["layla"].clone()) {
                if l["ready"] == true {
                    ui.label(egui::RichText::new("Layla is installed.").small().color(p.text_muted));
                } else if let Some(job) = &self.install_job {
                    let (d, t) = self.install_progress;
                    ui.add(ProgressBar::new(if t > 0 { d as f32 / t as f32 } else { 0.0 }));
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("{} of {} MB", d / 1_000_000, t / 1_000_000)).small().color(p.text_muted));
                        if ui.add(Button::new("Cancel").outline()).clicked() { job.cancel(); }
                    });
                } else {
                    ui.label(egui::RichText::new("Layla needs a one-time download of its model.").small().color(p.text_muted));
                    if ui.add(Button::icon_text(glyphs::DOWNLOAD, "Download Layla (about 840 MB)").outline()).clicked() {
                        self.install_error = None;
                        self.install_progress = (0, 0);
                        self.install_job = Some(call(ctx, "ai.layla_install", json!({})));
                    }
                    if let Some(e) = &self.install_error { ui.label(egui::RichText::new(e).small().color(p.danger)); }
                }
            }
        }
        ui.add_space(14.0);
        ui.separator();
        ui.add_space(8.0);
        ui.add(Switch::new(&mut self.max_effort, "Max Effort"));
        ui.label(egui::RichText::new("Plans, checks the evidence and audits its answer in several provider calls. Slower, and uses more of your quota.")
            .small().color(p.text_muted));
        ui.add_space(14.0);
        if let Some(rt) = self.runtime.clone() {
            CollapsingSection::new("ai_skills", format!("Installed Skills ({})", rt["skills"].as_array().map_or(0, Vec::len))).show(ui, |ui| {
                for s in rt["skills"].as_array().into_iter().flatten() {
                    ui.label(egui::RichText::new(s["name"].as_str().unwrap_or("")).strong().color(p.text));
                    ui.label(egui::RichText::new(s["description"].as_str().unwrap_or("")).small().color(p.text_muted));
                    ui.add_space(6.0);
                }
            });
            CollapsingSection::new("ai_agent", "Agent definition").show(ui, |ui| {
                ui.label(egui::RichText::new(rt["agent"].as_str().unwrap_or("")).small().color(p.text_muted));
            });
        }
    }
}

fn skills_line(ui: &mut egui::Ui, s: &Value, p: &elegance::Palette) {
    let pairs = |k: &str| s[k].as_array().into_iter().flatten()
        .map(|a| format!("{} {:.2}", a[0].as_str().unwrap_or(""), a[1].as_f64().unwrap_or(0.0))).collect::<Vec<_>>();
    let (auto, hint) = (pairs("auto"), pairs("hint"));
    let text = if let Some(e) = s["error"].as_str() { format!("Skill router: {e}") } else {
        let mut parts = vec![];
        if !auto.is_empty() { parts.push(format!("loaded {}", auto.join(", "))); }
        if !hint.is_empty() { parts.push(format!("suggested {}", hint.join(", "))); }
        if parts.is_empty() { return; }
        format!("Skills: {}", parts.join("; "))
    };
    ui.label(egui::RichText::new(text).small().color(p.text_muted));
}

/// Plain text with fenced code blocks in monospace. Antimony blocks are shown once, as proposal cards.
fn rich_text(ui: &mut egui::Ui, text: &str, p: &elegance::Palette) {
    for (k, part) in text.split("```").enumerate() {
        if k % 2 == 0 {
            let t = part.trim_matches('\n');
            if !t.is_empty() { ui.label(egui::RichText::new(t).color(p.text)); }
            continue;
        }
        let (lang, code) = part.split_once('\n').unwrap_or(("", part));
        let lang = lang.trim();
        if lang.eq_ignore_ascii_case("antimony") || lang.eq_ignore_ascii_case("ant") {
            ui.label(egui::RichText::new("Proposed model below.").italics().color(p.text_muted));
            continue;
        }
        egui::Frame::NONE.fill(p.input_bg).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(6)
            .inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(if lang.is_empty() { "code" } else { lang }).small().color(p.text_faint));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(Button::icon(glyphs::COPY, "Copy code").outline()).clicked() {
                            ui.ctx().copy_text(code.trim_end().to_string());
                        }
                    });
                });
                ui.label(egui::RichText::new(code.trim_end()).monospace().color(p.text));
            });
    }
}

fn proposal_card(ui: &mut egui::Ui, ctx: &mut AppCtx, card: &mut ProposalCard, p: &elegance::Palette) {
    let current = ctx.antimony().to_string();
    if card.diff.as_ref().is_none_or(|(against, _)| *against != current) {
        card.diff = Some((current.clone(), crate::app::diff_lines(&current, &card.text).into_iter().map(|(c, l)| (c, l.to_string())).collect()));
    }
    let diff = &card.diff.as_ref().unwrap().1;
    let (added, removed) = (diff.iter().filter(|d| d.0 == '+').count(), diff.iter().filter(|d| d.0 == '-').count());
    let same = added == 0 && removed == 0;
    let title = match &card.source { Some(s) => format!("Proposed model ({s})"), None => "Proposed model".into() };
    Card::new().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(title).strong().color(p.text));
            if same {
                ui.label(egui::RichText::new("same as the current model").small().color(p.text_muted));
            } else {
                ui.label(egui::RichText::new(format!("+{added}")).monospace().color(p.success));
                ui.label(egui::RichText::new(format!("-{removed}")).monospace().color(p.danger));
                ui.label(egui::RichText::new("lines").small().color(p.text_muted));
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some(state) = card.state {
                ui.label(egui::RichText::new(state).color(p.text_muted));
                return;
            }
            let apply = ui.add(Button::new("Apply to model").accent(Accent::Blue).enabled(!same)
                .disabled_reason(same.then_some("Identical to the current model")));
            if apply.clicked() {
                ctx.propose_model("Assistant proposal", card.text.clone()); // the shell shows its diff + Apply
            }
            if ui.add(Button::new(if card.show_diff { "Hide diff" } else { "Show diff" }).outline()).clicked() {
                card.show_diff = !card.show_diff;
            }
            if ui.add(Button::new("Discard").outline()).clicked() { card.state = Some("Discarded."); }
        });
        if card.show_diff && card.state.is_none() {
            ui.add_space(6.0);
            {
                for (op, line) in diff {
                    let (bg, fg) = match op {
                        '+' => (p.success.gamma_multiply(0.14), p.text),
                        '-' => (p.danger.gamma_multiply(0.14), p.text),
                        _ => (egui::Color32::TRANSPARENT, p.text_muted),
                    };
                    egui::Frame::NONE.fill(bg).inner_margin(egui::Margin::symmetric(6, 0)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new(format!("{op} {line}")).monospace().color(fg));
                    });
                }
            }
        }
    });
}

