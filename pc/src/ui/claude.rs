//! Rubrique « Claude » des réglages : l'adresse à donner à Claude, ou l'état de la connexion et ses
//! dernières actions. Mêmes textes que claude.js (web) et ClaudeSettings.kt (Android).

use super::account::{line, soft_button};
use super::app::App;
use super::load::Load;
use super::theme::*;
use super::widgets::*;
use egui::{Align2, CornerRadius, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use serde_json::Value;
use std::time::{Duration, Instant};

const URL: &str = "https://mamusique-web.dev.tweastly.com/mcp";
const CONNECTORS: &str = "https://claude.ai/customize/connectors";
/// La connexion se fait dans le navigateur : l'état est relu tant que la rubrique est affichée.
const AGAIN: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Link {
    load: Option<Load<Value>>,
    asked: Option<Instant>,
    /// Dernière réponse, gardée à l'écran pendant qu'on redemande.
    last: Option<Result<Value, String>>,
    copied: Option<Instant>,
}

fn ask(app: &App, method: reqwest::Method) -> Load<Value> {
    let api = app.api.clone();
    Load::spawn(&app.ctx, move || {
        let token = api.auth.access_token().ok_or("Non connecté")?;
        let url = format!("{}/claude/status", crate::server::SITE);
        let r = api.http.request(method, url).bearer_auth(token).timeout(Duration::from_secs(20)).send().map_err(|e| e.to_string())?;
        let r = r.error_for_status().map_err(|e| e.to_string())?;
        r.json().map_err(|e| e.to_string())
    })
}

/// L'heure aujourd'hui, sinon le jour.
fn when(at: i64) -> String {
    const MONTHS: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
    use chrono::{Datelike, Local, TimeZone};
    let Some(d) = Local.timestamp_millis_opt(at).single() else { return String::new() };
    if d.date_naive() == Local::now().date_naive() { d.format("%H:%M").to_string() } else { format!("{} {}", d.day(), MONTHS[d.month0() as usize]) }
}

fn width(ui: &Ui, text: &str) -> f32 {
    galley(ui, text, bold(14.0), TEXT, 260.0).size().x + 58.0
}

impl App {
    pub(super) fn claude_tab(&mut self, ui: &mut Ui) {
        if let Some(r) = self.claude.load.as_ref().and_then(|l| l.get()) {
            self.claude.last = Some((*r).clone());
            self.claude.load = None;
        }
        if self.claude.load.is_none() && self.claude.asked.is_none_or(|t| t.elapsed() > AGAIN) {
            self.claude.asked = Some(Instant::now());
            self.claude.load = Some(ask(self, reqwest::Method::GET));
        }
        ui.ctx().request_repaint_after(AGAIN);
        match self.claude.last.clone() {
            None => {
                label(ui, "Vérification…", regular(13.0), MUTED);
            }
            Some(Err(_)) => {
                label(ui, "L'état de la connexion n'a pas pu être lu.", regular(13.0), MUTED);
                ui.add_space(16.0);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                let w = width(ui, "Réessayer");
                if soft_button(ui, ph::ARROWS_CLOCKWISE, "Réessayer", pos2(r.left() + w, r.center().y)) {
                    self.claude.asked = None;
                    self.claude.last = None;
                }
            }
            Some(Ok(v)) if v["connected"] == true => self.claude_linked(ui, &v),
            Some(Ok(_)) => self.claude_steps(ui),
        }
    }

    fn claude_linked(&mut self, ui: &mut Ui, v: &Value) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let c = pos2(r.left() + 20.0, r.center().y);
        ui.painter().circle_filled(c, 20.0, BG);
        icon_char(ui, c, ph::CHECK, 20.0, super::account::GREEN, false);
        line(ui, r.left() + 54.0, r.center().y - 10.0, "Claude est connecté", bold(15.0), TEXT, 250.0);
        line(ui, r.left() + 54.0, r.center().y + 12.0, "À ton compte SB'Music", regular(13.0), MUTED, 250.0);
        if soft_button(ui, ph::LINK_BREAK, "Déconnecter", r.right_center()) {
            self.claude.asked = Some(Instant::now());
            self.claude.load = Some(ask(self, reqwest::Method::DELETE));
            self.claude.last = None;
        }
        let actions = v["actions"].as_array().cloned().unwrap_or_default();
        if actions.is_empty() {
            return;
        }
        ui.add_space(22.0);
        label(ui, "Ses dernières actions", bold(15.0), TEXT);
        ui.add_space(4.0);
        for a in &actions {
            let glyph = match a["kind"].as_str().unwrap_or("") {
                "play" => ph::PLAY,
                "list" => ph::QUEUE,
                "heart" => ph::HEART,
                "tune" => ph::SLIDERS_HORIZONTAL,
                _ => ph::CHECK,
            };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
            icon_char(ui, pos2(r.left() + 9.0, r.center().y), glyph, 18.0, MUTED, false);
            let at = galley(ui, &when(a["at"].as_i64().unwrap_or(0)), regular(13.0), MUTED, 90.0);
            let end = r.right() - 8.0 - at.size().x;
            ui.painter().galley(pos2(end, r.center().y - at.size().y / 2.0), at, MUTED);
            line(ui, r.left() + 30.0, r.center().y, a["text"].as_str().unwrap_or(""), semibold(14.0), TEXT, end - r.left() - 42.0);
        }
    }

    fn claude_steps(&mut self, ui: &mut Ui) {
        label(ui, "Demande à Claude de chercher, de lancer un titre ou de créer une playlist.", regular(13.0), MUTED);
        ui.add_space(16.0);
        let step = |ui: &mut Ui, n: usize, lines: &[&str]| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0 + 20.0 * lines.len() as f32), Sense::hover());
            let c = pos2(r.left() + 14.0, r.top() + 14.0);
            ui.painter().circle_filled(c, 14.0, SURFACE2);
            ui.painter().text(c, Align2::CENTER_CENTER, n.to_string(), extrabold(13.0), TEXT);
            for (i, text) in lines.iter().enumerate() {
                line(ui, r.left() + 40.0, r.top() + 14.0 + 20.0 * i as f32, text, regular(14.0), TEXT, r.width() - 40.0);
            }
        };
        step(ui, 1, &["Copie l'adresse de MaMusique."]);
        ui.add_space(6.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
        let field = Rect::from_min_max(pos2(r.left() + 40.0, r.top()), r.max);
        ui.painter().rect_filled(field, CornerRadius::same(16), BG);
        let done = self.claude.copied.is_some_and(|t| t.elapsed() < Duration::from_secs(2));
        let word = if done { "Copié" } else { "Copier" };
        line(ui, field.left() + 14.0, field.center().y, URL.trim_start_matches("https://"), regular(13.0), TEXT, field.width() - width(ui, word) - 30.0);
        if soft_button(ui, if done { ph::CHECK } else { ph::COPY }, word, field.right_center() - vec2(4.0, 0.0)) {
            ui.ctx().copy_text(URL.into());
            self.claude.copied = Some(Instant::now());
            ui.ctx().request_repaint_after(Duration::from_secs(2));
        }
        ui.add_space(14.0);
        step(ui, 2, &["Dans Claude, sur ordinateur, ouvre Connecteurs, puis ajoute", "un connecteur personnalisé avec cette adresse."]);
        ui.add_space(14.0);
        step(ui, 3, &["Appuie sur Autoriser."]);
        ui.add_space(18.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let w = width(ui, "Ouvrir Claude");
        if soft_button(ui, ph::ARROW_SQUARE_OUT, "Ouvrir Claude", pos2(r.left() + w, r.center().y)) {
            super::outage::open_url(CONNECTORS);
        }
        ui.add_space(8.0);
    }
}
