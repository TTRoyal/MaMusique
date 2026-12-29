//! État de l'app : navigation, bibliothèque, actions (aimer, playlists…).

use super::load::Load;
use super::theme;
use crate::api::Api;
use crate::api::models::*;
use crate::deck::Deck;
use crate::devices::Devices;
use crate::onair::{self, Show};
use crate::party::Party;
use crate::player::Player;
use crate::update::Updater;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq)]
pub enum Screen {
    Home,
    Search,
    Album(String, Option<Album>),
    Artist(String, Option<Artist>),
    Playlist(String, Option<Playlist>),
    Liked,
    Recent,
    Mix,
    /// Une des playlists de la semaine, par son identifiant.
    ForYou(String),
    Genre(String),
    /// Toutes les playlists toutes prêtes.
    ReadyLists,
    /// L'une d'elles (ready.rs).
    Ready(String),
    Party,
    Radios,
    Podcasts,
    Show(String, Option<Show>),
    /// Bilan d'écoute : « 2026-12 », « 2026 », ou vide pour le mois en cours.
    Bilan(String),
}

pub struct HomeData {
    pub releases: Vec<Album>,
    pub recent: Vec<Track>,
    pub top_artists: Vec<Artist>,
    pub mix: Vec<Track>,
    pub mix_from_api: bool,
    pub related_to: Option<Artist>,
    pub related: Vec<Artist>,
}

pub struct SearchData {
    pub results: SearchResults,
    pub playlists: Vec<Playlist>,
}

pub enum NameDialog {
    Create { text: String, add: Vec<String> },
    Rename { id: String, text: String },
    ConfirmDelete { id: String, name: String },
}

pub struct App {
    pub api: Arc<Api>,
    /// Le lecteur commun à tous tes appareils.
    pub player: Arc<Deck>,
    pub images: Arc<crate::images::Images>,
    pub updater: Arc<Updater>,
    pub party: Arc<Party>,
    pub devices: Arc<Devices>,
    /// Affichage « télé » de la soirée, en plein écran.
    pub party_tv: bool,
    /// Confirmation avant de terminer la soirée.
    pub party_end: bool,
    /// Invité déplié dans la liste.
    pub party_guest: Option<String>,
    /// Titre de la file en train d'être déplacé : sa position et son id.
    pub queue_drag: Option<(usize, String)>,
    /// QR code affiché, avec le lien qu'il contient.
    pub party_qr: Option<(String, egui::TextureHandle)>,

    pub logged_in: bool,
    pub login_busy: Arc<std::sync::atomic::AtomicBool>,
    pub login_error: Arc<Mutex<Option<String>>>,
    pub login_done: Arc<std::sync::atomic::AtomicBool>,
    pub client_id_input: String,

    pub screen: Screen,
    pub back: Vec<Screen>,
    pub forward: Vec<Screen>,
    pub scroll_to_top: bool,

    pub user: Option<Load<User>>,
    pub playlists: Option<Load<Vec<Playlist>>>,
    pub saved_albums: Option<Load<Vec<Album>>>,
    pub followed: Option<Load<Vec<Artist>>>,
    pub liked: Arc<Mutex<HashSet<String>>>,
    pub liked_tracks: Option<Load<Vec<Track>>>,
    pub saved_album_ids: Arc<Mutex<HashSet<String>>>,

    pub home: Option<Load<HomeData>>,
    pub albums: HashMap<String, Load<AlbumPage>>,
    pub artists: HashMap<String, Load<ArtistPage>>,
    /// Toutes les chansons d\'un artiste, chargées à la demande.
    pub artist_all: HashMap<String, Load<Vec<Track>>>,
    pub playlist_pages: HashMap<String, Load<PlaylistPage>>,
    /// Liste lancée depuis sa pochette, le temps que ses titres arrivent, et ce que jouait le lecteur à ce moment-là.
    pub starting: Option<(Screen, super::pick::Origin)>,
    pub recent: Option<Load<Vec<Track>>>,
    pub mix: Option<Load<Vec<Track>>>,
    pub home_day: i64,
    /// Playlists de la semaine, avec le lundi où elle commence.
    pub week: Option<(i64, Load<Vec<crate::reco::algo::Weekly>>)>,

    /// Pages des styles, avec le jour où elles ont été lues.
    /// Tuiles des styles, dans l'ordre choisi à l'ouverture de la page, et la dernière image où on les a vues.
    pub rows: super::home_rows::HomeRows,
    pub tiles: (u64, Vec<&'static crate::genres::Genre>),
    pub genres: HashMap<String, (i64, Load<crate::genres::GenrePage>)>,

    pub search_q: String,
    pub search_edited: Option<Instant>,
    pub search: Option<(String, Load<SearchData>)>,
    pub search_filter: usize,
    pub focus_search: bool,

    pub on_air: super::onair::OnAirPages,
    pub bilan: super::bilan::Bilan,

    pub home_filter: usize,
    /// Nouveautés dépliées dans le bandeau de mise à jour.
    pub news_open: bool,
    pub lib_tab: usize,
    pub show_queue: bool,
    pub full_player: bool,
    /// Paroles à la place de la pochette dans le lecteur plein écran.
    pub show_lyrics: bool,
    pub lyrics: HashMap<String, Load<crate::api::lyrics::Lyrics>>,
    pub released: HashMap<String, Load<Option<String>>>,
    /// Fenêtre passée en plein écran (comme F11) par le bouton du lecteur.
    pub os_fullscreen: bool,
    /// Fenêtre Réglages, sur la rubrique ouverte.
    pub settings: Option<super::account::Tab>,
    pub profile: super::account::ProfileEdit,
    pub claude: super::claude::Link,
    pub dialog: Option<NameDialog>,
    /// « Personnaliser » ouvert sur une playlist.
    pub editor: Option<super::playlist_editor::Editor>,
    /// Noms changés, montrés sans attendre que SB'Music les rende.
    pub renamed: Arc<Mutex<HashMap<String, String>>>,
    /// Pochettes des premiers titres de chaque playlist (covers en mosaïque ou du 1er titre).
    pub thumbs: HashMap<String, Vec<String>>,
    /// Couleur vive de la page affichée, et du lecteur.
    pub page_accent: egui::Color32,
    pub play_accent: egui::Color32,
    pub toast: Arc<Mutex<Option<(String, Instant)>>>,
    pub ctx: egui::Context,
    pub pending_playlists_reload: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub pending_album_reload: Option<Arc<Mutex<Option<Load<Vec<Album>>>>>>,
    /// Abonnements changés localement (affichage immédiat) ; annulés si l'API refuse.
    pub follow_override: HashMap<String, (bool, Artist)>,
    pub follow_failed: Arc<Mutex<Vec<String>>>,
    /// Artistes dont on affiche les 10 titres phares au lieu de 5.
    pub artist_expanded: HashSet<String>,
    pub artist_lookup: Option<Load<Artist>>,
    /// « A & B » : choix de l'artiste à ouvrir.
    /// Texte copiable (diagnostic quand un artiste est introuvable).
    pub debug_text: Option<String>,
    pub go_back_later: bool,
    pub go_forward_later: bool,
    pub search_later: bool,
    /// Nombre de retours de SB'Music déjà pris en compte (`outage::View::returns`).
    pub outage_returns: u32,
}

impl App {
    pub fn new(ctx: &egui::Context, api: Arc<Api>, player: Arc<Player>, images: Arc<crate::images::Images>, updater: Arc<Updater>) -> Self {
        let logged_in = api.auth.logged_in();
        let show_queue = crate::store::settings().get_bool("show_queue").unwrap_or(true);
        let show_lyrics = crate::store::settings().get_bool("show_lyrics").unwrap_or(false);
        crate::outage::start(ctx, api.http.clone(), api.auth.clone());
        let party = Party::new(ctx, api.clone(), player.clone());
        let devices = Devices::start(ctx, api.clone(), player.clone(), party.clone());
        let mut app = App {
            player: Deck::new(player, devices.clone()),
            party,
            devices,
            party_tv: false,
            party_end: false,
            party_guest: None,
            queue_drag: None,
            party_qr: None,
            api,
            images,
            updater,
            logged_in,
            login_busy: Default::default(),
            login_error: Default::default(),
            login_done: Default::default(),
            client_id_input: crate::store::settings().get_str("client_id").unwrap_or_default(),
            screen: Screen::Home,
            back: vec![],
            forward: vec![],
            scroll_to_top: false,
            user: None,
            playlists: None,
            saved_albums: None,
            followed: None,
            liked: Default::default(),
            liked_tracks: None,
            saved_album_ids: Default::default(),
            home: None,
            albums: HashMap::new(),
            artists: HashMap::new(),
            artist_all: HashMap::new(),
            playlist_pages: HashMap::new(),
            starting: None,
            recent: None,
            mix: None,
            week: None,
            home_day: 0,
            rows: Default::default(),
            tiles: Default::default(),
            genres: HashMap::new(),
            search_q: String::new(),
            search_edited: None,
            search: None,
            search_filter: 0,
            focus_search: false,
            on_air: Default::default(),
            bilan: Default::default(),
            home_filter: 0,
            news_open: false,
            lib_tab: 0,
            show_queue,
            full_player: false,
            show_lyrics,
            lyrics: HashMap::new(),
            released: HashMap::new(),
            os_fullscreen: false,
            settings: None,
            profile: Default::default(),
            claude: Default::default(),
            dialog: None,
            editor: None,
            renamed: Default::default(),
            thumbs: crate::store::read_json("playlist-thumbs.json").unwrap_or_default(),
            page_accent: theme::ACCENT,
            play_accent: theme::ACCENT,
            toast: Default::default(),
            ctx: ctx.clone(),
            pending_playlists_reload: None,
            pending_album_reload: None,
            follow_override: HashMap::new(),
            follow_failed: Arc::new(Mutex::new(Vec::new())),
            artist_expanded: HashSet::new(),
            artist_lookup: None,
            debug_text: None,
            go_back_later: false,
            go_forward_later: false,
            search_later: false,
            outage_returns: 0,
        };
        if logged_in {
            app.load_library();
        }
        app
    }

    pub fn toast(&self, msg: impl Into<String>) {
        *self.toast.lock().unwrap() = Some((msg.into(), Instant::now()));
        self.ctx.request_repaint();
    }

    pub(super) fn toast_handle(&self) -> (Arc<Mutex<Option<(String, Instant)>>>, egui::Context) {
        (self.toast.clone(), self.ctx.clone())
    }

    /* ---------- Navigation ---------- */

    pub fn open(&mut self, s: Screen) {
        if s == self.screen {
            self.scroll_to_top = true;
            return;
        }
        if s == Screen::Podcasts {
            // « Reprendre » doit connaître ce qui vient d'être écouté ailleurs.
            crate::reco::sync::wake();
        }
        let old = std::mem::replace(&mut self.screen, s);
        self.back.push(old);
        if self.back.len() > 50 {
            self.back.remove(0);
        }
        self.forward.clear();
        self.scroll_to_top = true;
        self.full_player = false;
    }

    pub fn go_back(&mut self) {
        if let Some(s) = self.back.pop() {
            let cur = std::mem::replace(&mut self.screen, s);
            self.forward.push(cur);
            self.scroll_to_top = true;
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(s) = self.forward.pop() {
            let cur = std::mem::replace(&mut self.screen, s);
            self.back.push(cur);
            self.scroll_to_top = true;
        }
    }

    /* ---------- Bibliothèque ---------- */

    pub fn load_library(&mut self) {
        let ctx = self.ctx.clone();
        let api = self.api.clone();
        self.user = Some(Load::spawn(&ctx, move || api.me().map_err(|e| e.message)));
        self.reload_playlists();
        let api = self.api.clone();
        let ids = self.saved_album_ids.clone();
        self.saved_albums = Some(Load::spawn(&ctx, move || {
            let l = api.saved_albums().map_err(|e| e.message)?;
            *ids.lock().unwrap() = l.iter().map(|a| a.id.clone()).collect();
            Ok(l)
        }));
        let api = self.api.clone();
        self.followed = Some(Load::spawn(&ctx, move || api.followed_artists().map_err(|e| e.message)));
        self.reload_liked();
    }

    pub fn reload_playlists(&mut self) {
        let api = self.api.clone();
        self.playlists = Some(Load::spawn(&self.ctx, move || api.my_playlists().map_err(|e| e.message)));
    }

    pub fn reload_liked(&mut self) {
        let api = self.api.clone();
        let liked = self.liked.clone();
        self.liked_tracks = Some(Load::spawn(&self.ctx, move || {
            let l = api.liked_tracks().map_err(|e| e.message)?;
            *liked.lock().unwrap() = l.iter().map(|t| t.id.clone()).collect();
            Ok(l)
        }));
    }

    pub fn my_playlists(&self) -> Vec<Playlist> {
        let mut l: Vec<Playlist> = self.playlists.as_ref().and_then(|l| l.get()).and_then(|r| r.as_ref().as_ref().ok().cloned()).unwrap_or_default();
        l.iter_mut().for_each(|p| p.name = self.playlist_name(&p.id, &p.name));
        l
    }

    pub fn load_album(&mut self, id: &str) {
        let (api, id2) = (self.api.clone(), id.to_string());
        self.albums.insert(id.to_string(), Load::spawn(&self.ctx, move || api.album(&id2).map_err(|e| e.message)));
    }

    pub fn load_artist(&mut self, id: &str) {
        let (api, id2) = (self.api.clone(), id.to_string());
        self.artists.insert(id.to_string(), Load::spawn(&self.ctx, move || api.artist(&id2).map_err(|e| e.message)));
    }

    /// Le choix du jour d'un style.
    pub fn load_genre(&mut self, g: &'static crate::genres::Genre) {
        let (api, day) = (self.api.clone(), crate::reco::today());
        self.genres.insert(g.id.into(), (day, Load::spawn(&self.ctx, move || api.genre(g, day).map_err(|e| e.message))));
    }

    pub fn load_playlist(&mut self, id: &str) {
        let (api, id2) = (self.api.clone(), id.to_string());
        self.playlist_pages.insert(id.to_string(), Load::spawn(&self.ctx, move || api.playlist(&id2).map_err(|e| e.message)));
    }

    /// Pour une radio : gardée ; pour un épisode : podcast suivi.
    pub fn is_liked(&self, t: &Track) -> bool {
        if t.is_on_air() {
            return onair::is_kept(&t.id) || t.show_id().is_some_and(onair::is_followed);
        }
        self.liked.lock().unwrap().contains(&t.id)
    }

    pub fn toggle_like(&mut self, t: &Track) {
        let like = !self.is_liked(t);
        if let Some(s) = onair::Station::of(t) {
            return self.keep_station(&s, like);
        }
        if let Some(id) = t.show_id() {
            let s = Show { id: id.into(), name: t.artist.clone(), image: t.thumbnail.clone(), ..Default::default() };
            return self.follow_show(&s, like);
        }
        {
            let mut l = self.liked.lock().unwrap();
            if like {
                l.insert(t.id.clone());
            } else {
                l.remove(&t.id);
            }
        }
        let api = self.api.clone();
        let liked = self.liked.clone();
        let (id, track) = (t.id.clone(), t.clone());
        let (toast, ctx) = self.toast_handle();
        std::thread::spawn(move || {
            let r = api.set_liked(std::slice::from_ref(&id), like);
            if r.is_ok() {
                crate::reco::log::like(&track, like);
            }
            let msg = match r {
                Ok(()) => if like { "Ajouté aux titres likés" } else { "Retiré des titres likés" }.to_string(),
                Err(e) => {
                    let mut l = liked.lock().unwrap();
                    if like {
                        l.remove(&id);
                    } else {
                        l.insert(id.clone());
                    }
                    format!("Impossible : {}", e.message.lines().next().unwrap_or(""))
                }
            };
            *toast.lock().unwrap() = Some((msg, Instant::now()));
            ctx.request_repaint();
        });
        // La liste « Titres likés » sera rechargée à la prochaine ouverture.
        if let Screen::Liked = self.screen {
        } else {
            self.liked_tracks = None;
        }
    }

    pub fn is_disliked(&self, id: &str) -> bool {
        crate::api::is_disliked(id)
    }

    /// « Je n'aime pas » : retire des likés, passe au suivant si c'est le titre en cours,
    /// et l'exclut du mix du jour et des recommandations. Un second appui annule.
    pub fn toggle_dislike(&mut self, t: &Track) {
        let on = !self.is_disliked(&t.id);
        crate::api::set_disliked(&t.id, on);
        crate::reco::log::dislike(t, on);
        if on {
            if self.is_liked(t) {
                self.toggle_like(t);
            }
            if self.player.current().is_some_and(|c| c.id == t.id) {
                self.player.next();
            }
            self.toast("Tu ne verras plus ce titre dans ton mix");
        } else {
            self.toast("« Je n'aime pas » annulé");
        }
        // Le mix du jour sera recalculé sans ce titre.
        self.mix = None;
    }

    pub fn is_album_saved(&self, id: &str) -> bool {
        self.saved_album_ids.lock().unwrap().contains(id)
    }

    pub fn toggle_album_saved(&mut self, a: &Album) {
        let save = !self.is_album_saved(&a.id);
        {
            let mut s = self.saved_album_ids.lock().unwrap();
            if save {
                s.insert(a.id.clone());
            } else {
                s.remove(&a.id);
            }
        }
        let api = self.api.clone();
        let ids = self.saved_album_ids.clone();
        let id = a.id.clone();
        let (toast, ctx) = self.toast_handle();
        let ctx2 = self.ctx.clone();
        let api2 = self.api.clone();
        let reload = Arc::new(Mutex::new(None::<Load<Vec<Album>>>));
        let reload2 = reload.clone();
        std::thread::spawn(move || {
            let msg = match api.set_album_saved(&id, save) {
                Ok(()) => {
                    *reload2.lock().unwrap() = Some(Load::spawn(&ctx2, move || api2.saved_albums().map_err(|e| e.message)));
                    if save { "Album ajouté à ta bibliothèque" } else { "Album retiré de ta bibliothèque" }.to_string()
                }
                Err(e) => {
                    let mut s = ids.lock().unwrap();
                    if save {
                        s.remove(&id);
                    } else {
                        s.insert(id.clone());
                    }
                    format!("Impossible : {}", e.message.lines().next().unwrap_or(""))
                }
            };
            *toast.lock().unwrap() = Some((msg, Instant::now()));
            ctx.request_repaint();
        });
        self.pending_album_reload = Some(reload);
    }

    /// Plein écran de la fenêtre (sans bordure ni barre des tâches), comme F11.
    pub fn set_os_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        if self.os_fullscreen == on {
            return;
        }
        self.os_fullscreen = on;
        // Windows : plein écran maison (pas de flash noir au changement de focus).
        if !crate::fullscreen::set(on) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        }
    }

    /// Ouvre la page d'un des artistes d'un titre (« A & B » : chaque nom est un lien).
    /// L'id d'artiste du titre est celui de l'artiste principal (le premier nom).
    pub fn open_artist_of(&mut self, t: &Track, name: &str) {
        if let Some(id) = t.show_id() {
            return self.open(Screen::Show(id.into(), None));
        }
        if t.is_radio() {
            return self.open(Screen::Radios);
        }
        let names = crate::api::split_artists(&t.artist);
        let is_main = names.first().is_some_and(|n| n == name);
        match &t.artist_id {
            Some(id) if !id.is_empty() && is_main => self.open(Screen::Artist(id.clone(), None)),
            _ => self.open_artist_name(name),
        }
    }

    pub fn open_artist_name(&mut self, name: &str) {
        let name = &crate::api::clean_artist_name(name);
        let id = format!("name:{name}");
        self.open(Screen::Artist(id.clone(), Some(Artist { id, name: name.to_string(), image: None })));
    }

    pub fn is_following(&self, id: &str) -> bool {
        if let Some((on, _)) = self.follow_override.get(id) {
            return *on;
        }
        self.followed.as_ref().and_then(|l| l.ok()).map(|l| l.iter().any(|a| a.id == id)).unwrap_or(false)
    }

    /// Artistes suivis, avec les changements locaux pas encore rechargés.
    pub fn followed_view(&self) -> Option<Result<Vec<Artist>, String>> {
        let base = self.followed.as_ref()?.get()?;
        let mut list = match base.as_ref() {
            Ok(l) => l.clone(),
            Err(e) => return Some(Err(e.clone())),
        };
        for (id, (on, a)) in &self.follow_override {
            let present = list.iter().any(|x| &x.id == id);
            if *on && !present {
                list.insert(0, a.clone());
            } else if !*on && present {
                list.retain(|x| &x.id != id);
            }
        }
        Some(Ok(list))
    }

    pub fn toggle_follow(&mut self, a: &Artist) {
        let on = !self.is_following(&a.id);
        self.follow_override.insert(a.id.clone(), (on, a.clone()));
        if let Some(n) = a.id.strip_prefix("name:") {
            // Suivi gardé dans l'app, avec la photo pour la bibliothèque.
            crate::api::set_followed_name(n, a.image.as_deref(), on);
        }
        let api = self.api.clone();
        let id = a.id.clone();
        let name = a.name.clone();
        let failed = self.follow_failed.clone();
        let (toast, ctx) = self.toast_handle();
        std::thread::spawn(move || {
            let msg = match api.set_following(&id, on) {
                Ok(()) => if on { format!("Tu suis {name}") } else { format!("Tu ne suis plus {name}") },
                Err(e) => {
                    failed.lock().unwrap().push(id);
                    format!("Impossible : {}", e.message.lines().next().unwrap_or(""))
                }
            };
            *toast.lock().unwrap() = Some((msg, Instant::now()));
            ctx.request_repaint();
        });
    }

    pub fn add_to_playlist(&mut self, playlist: &Playlist, ids: Vec<String>) {
        let api = self.api.clone();
        let pid = playlist.id.clone();
        let name = playlist.name.clone();
        let (toast, ctx) = self.toast_handle();
        self.playlist_pages.remove(&pid);
        std::thread::spawn(move || {
            let msg = match api.add_to_playlist(&pid, &ids) {
                Ok(()) => format!("Ajouté à « {name} »"),
                Err(e) => format!("Impossible d'ajouter : {}", e.message.lines().next().unwrap_or("")),
            };
            *toast.lock().unwrap() = Some((msg, Instant::now()));
            ctx.request_repaint();
        });
    }

    pub fn create_playlist(&mut self, name: String, add: Vec<String>) {
        let api = self.api.clone();
        let (toast, ctx) = self.toast_handle();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d2 = done.clone();
        std::thread::spawn(move || {
            let msg = match api.create_playlist(&name) {
                Ok(p) => {
                    let added = if add.is_empty() || p.id.is_empty() { Ok(()) } else { api.add_to_playlist(&p.id, &add) };
                    match added {
                        Ok(()) => format!("Playlist « {} » créée", p.name),
                        Err(e) => format!("Playlist créée, mais sans ses titres : {}", e.message.lines().next().unwrap_or("")),
                    }
                }
                Err(e) => format!("Création impossible : {}", e.message.lines().next().unwrap_or("")),
            };
            d2.store(true, std::sync::atomic::Ordering::Relaxed);
            *toast.lock().unwrap() = Some((msg, Instant::now()));
            ctx.request_repaint();
        });
        self.pending_playlists_reload = Some(done);
    }

    pub fn rename_playlist(&mut self, id: String, name: String) {
        let api = self.api.clone();
        let (toast, ctx) = self.toast_handle();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d2 = done.clone();
        let renamed = self.renamed.clone();
        renamed.lock().unwrap().insert(id.clone(), name.clone());
        std::thread::spawn(move || {
            let msg = match api.rename_playlist(&id, &name) {
                Ok(()) => "Playlist renommée".to_string(),
                Err(e) => {
                    renamed.lock().unwrap().remove(&id);
                    format!("Impossible de renommer : {}", e.message.lines().next().unwrap_or(""))
                }
            };
            d2.store(true, std::sync::atomic::Ordering::Relaxed);
            *toast.lock().unwrap() = Some((msg, Instant::now()));
            ctx.request_repaint();
        });
        self.pending_playlists_reload = Some(done);
    }

    pub fn delete_playlist(&mut self, id: String) {
        let api = self.api.clone();
        let (toast, ctx) = self.toast_handle();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d2 = done.clone();
        if self.editor.as_ref().is_some_and(|e| e.id == id) {
            self.cancel_editor();
        }
        if matches!(&self.screen, Screen::Playlist(pid, _) if *pid == id) {
            self.go_back();
            self.forward.clear();
        }
        std::thread::spawn(move || {
            crate::playlists::forget(&api, &id);
            let msg = match api.delete_playlist(&id) {
                Ok(true) => "Playlist supprimée".to_string(),
                Ok(false) => "Playlist retirée de l'app (SB'Music ne permet pas encore de la supprimer)".to_string(),
                Err(e) => format!("Suppression impossible : {}", e.message.lines().next().unwrap_or("")),
            };
            d2.store(true, std::sync::atomic::Ordering::Relaxed);
            *toast.lock().unwrap() = Some((msg, Instant::now()));
            ctx.request_repaint();
        });
        self.pending_playlists_reload = Some(done);
    }

    pub fn remove_from_playlist(&mut self, pid: String, tid: String) {
        let api = self.api.clone();
        let (toast, ctx) = self.toast_handle();
        let ctx2 = self.ctx.clone();
        let api2 = self.api.clone();
        let p2 = pid.clone();
        // Recharge la page une fois la suppression faite.
        self.playlist_pages.insert(
            pid.clone(),
            Load::spawn(&ctx2, move || {
                let r = api.remove_from_playlist(&pid, &tid);
                let msg = match &r {
                    Ok(()) => "Retiré de la playlist".to_string(),
                    Err(e) => format!("Impossible : {}", e.message.lines().next().unwrap_or("")),
                };
                *toast.lock().unwrap() = Some((msg, Instant::now()));
                ctx.request_repaint();
                api2.playlist(&p2).map_err(|e| e.message)
            }),
        );
    }

    /// Traite les rechargements demandés par les actions terminées.
    pub fn poll_pending(&mut self) {
        if self.logged_in {
            self.after_outage();
        }
        if let Some(r) = self.artist_lookup.as_ref().and_then(|l| l.get()) {
            self.artist_lookup = None;
            match r.as_ref() {
                Ok(a) => self.open(Screen::Artist(a.id.clone(), Some(a.clone()))),
                Err(e) => self.debug_text = Some(e.clone()),
            }
        }
        for id in std::mem::take(&mut *self.follow_failed.lock().unwrap()) {
            self.follow_override.remove(&id);
        }
        if crate::reco::sync::LISTS_CHANGED.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.follow_override.retain(|id, _| !id.starts_with("name:"));
            let api = self.api.clone();
            self.followed = Some(Load::spawn(&self.ctx, move || api.followed_artists().map_err(|e| e.message)));
            self.reload_playlists();
        }
        if let Some(d) = &self.pending_playlists_reload {
            if d.load(std::sync::atomic::Ordering::Relaxed) {
                self.pending_playlists_reload = None;
                self.reload_playlists();
            }
        }
        // SB'Music rend le nouveau nom : plus besoin de le garder à part.
        if let Some(l) = self.playlists.as_ref().and_then(|l| l.ok()).filter(|_| !self.renamed.lock().unwrap().is_empty()) {
            self.renamed.lock().unwrap().retain(|id, n| l.iter().any(|p| p.id == *id && p.name != *n));
        }
        if let Some(r) = &self.pending_album_reload {
            if let Some(l) = r.lock().unwrap().take() {
                self.saved_albums = Some(l);
            }
        }
        if self.login_done.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.logged_in = self.api.auth.logged_in();
            if self.logged_in {
                self.load_library();
                self.home = None;
            }
        }
        if self.logged_in && !self.api.auth.logged_in() {
            // Session refusée par SB'Music (token révoqué) : retour à la connexion.
            self.logged_in = false;
            *self.login_error.lock().unwrap() = Some("Ta session SB'Music a expiré, reconnecte-toi.".into());
        }
    }

    pub fn logout(&mut self) {
        self.party.stop();
        self.cancel_editor();
        crate::server::forget();
        self.player.shutdown();
        self.api.auth.sign_out();
        // La prochaine connexion laisse choisir le compte.
        crate::store::settings().set("sb_session", false);
        crate::login_window::forget_session();
        crate::reco::forget_account();
        self.mix = None;
        self.week = None;
        self.genres.clear();
        self.rows = Default::default();
        self.logged_in = false;
        self.home = None;
        self.albums.clear();
        self.artists.clear();
        self.playlist_pages.clear();
        self.bilan.forget();
        self.user = None;
        self.playlists = None;
        self.liked.lock().unwrap().clear();
        self.screen = Screen::Home;
        self.back.clear();
        self.forward.clear();
    }

    /// Actions clavier différées (on ne peut pas emprunter l'app dans ctx.input).
    pub fn apply_later(&mut self) {
        if std::mem::take(&mut self.go_back_later) {
            self.go_back();
        }
        if std::mem::take(&mut self.go_forward_later) {
            self.go_forward();
        }
        self.start_picked();
        if std::mem::take(&mut self.search_later) && self.logged_in {
            self.focus_search = true;
            self.open(Screen::Search);
        }
    }

    pub fn player_bar_overlay_toast(&mut self, ui: &mut egui::Ui) {
        if let Some(msg) = self.current_toast() {
            let screen = ui.ctx().content_rect();
            let g = super::widgets::galley(ui, &msg, theme::bold(13.5), theme::ON_ACCENT, 520.0);
            let r = egui::Rect::from_center_size(egui::pos2(screen.center().x, screen.bottom() - 60.0), g.size() + egui::vec2(36.0, 22.0));
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("toast")));
            p.rect_filled(r, egui::CornerRadius::same(20), theme::TEXT);
            p.galley(r.center() - g.size() / 2.0, g, theme::ON_ACCENT);
        }
    }

    pub fn current_toast(&self) -> Option<String> {
        let t = self.toast.lock().unwrap();
        t.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_millis(2600)).map(|(m, _)| m.clone())
    }

    /// Le pseudo choisi dans MaMusique, sinon celui de SB'Music.
    pub fn user_name(&self) -> String {
        crate::profile::name().unwrap_or_else(|| self.sb_name())
    }

    pub fn sb_name(&self) -> String {
        self.user.as_ref().and_then(|l| l.get()).and_then(|r| r.as_ref().as_ref().ok().map(|u| u.name.clone())).unwrap_or_default()
    }

    pub fn tint_for(&self, url: Option<&str>, key: &str) -> egui::Color32 {
        // Teinte d'en-tête : couleur de la palette mêlée au bleu nuit (comme Android avec Palette).
        let _ = url;
        theme::mix(theme::HEADER, theme::color_for(key), 0.35)
    }
}
