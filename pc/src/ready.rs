//! Playlists toutes prêtes : top France, nouveautés, mode relax… Les titres viennent de playlists
//! publiques de Deezer, tenues à jour par ses équipes, et sont cherchés sur SB'Music au moment de les
//! jouer. Même liste et mêmes règles que web/public/js/ready.js et api/ReadyLists.kt : les modifier ensemble.

use crate::home_rows::Song;
use crate::reco::algo::noise;

#[derive(Clone, Copy, PartialEq)]
pub enum Order {
    /// Un classement numéroté.
    Top,
    /// L'ordre de Deezer.
    Keep,
    /// Tiré au sort chaque jour.
    Mix,
}

pub struct Ready {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// « #RRGGBB »
    pub color: &'static str,
    motif: &'static str,
    icon: &'static str,
    /// La playlist Deezer d'où viennent les titres.
    pub deezer: u64,
}

impl Ready {
    pub fn cover(&self) -> String {
        format!("drawn:{}:{}:{}", self.motif, self.icon, self.color)
    }
}

pub struct Group {
    pub name: &'static str,
    pub order: Order,
    pub lists: &'static [Ready],
}

const fn r(id: &'static str, name: &'static str, about: &'static str, color: &'static str, motif: &'static str, icon: &'static str, deezer: u64) -> Ready {
    Ready { id, name, about, color, motif, icon, deezer }
}

#[rustfmt::skip]
pub const GROUPS: [Group; 5] = [
    // <catalogue>
    Group { name: "Classements", order: Order::Top, lists: &[
        r("top-france", "Top France", "Les plus écoutés en France", "#3D78C2", "barres", "note", 1109890291),
        r("top-monde", "Top Monde", "Les plus écoutés dans le monde", "#2E7D6B", "disque", "note", 3155776842),
        r("tendances", "Tendances TikTok", "Ce qui tourne en ce moment", "#983A3A", "bandes", "eclair", 1589484015),
        r("top-usa", "Top USA", "Les plus écoutés aux États-Unis", "#4A5A8A", "barres", "note", 1313621735),
        r("top-uk", "Top Royaume-Uni", "Les plus écoutés au Royaume-Uni", "#7A4A2C", "barres", "note", 1111142221),
        r("top-belgique", "Top Belgique", "Les plus écoutés en Belgique", "#A87820", "barres", "note", 1266968331),
        r("top-espagne", "Top Espagne", "Les plus écoutés en Espagne", "#B5562B", "barres", "note", 1116190041),
    ] },
    Group { name: "Nouveautés", order: Order::Keep, lists: &[
        r("nouveautes", "Nouveautés", "Les sorties du vendredi", "#4E7F37", "sommets", "eclair", 1478649355),
        r("nouveautes-rap", "Nouveautés rap", "Le rap français du moment", "#983A3A", "damier", "eclair", 1071669561),
        r("nouveautes-electro", "Nouveautés électro", "Les derniers sons électro", "#3F5F9E", "bandes", "eclair", 2143562442),
        r("nouveautes-chanson", "Nouveautés chanson", "La chanson française d’aujourd’hui", "#35708F", "vagues", "eclair", 957995855),
        r("rnb", "R&B du moment", "Les hits R&B en France", "#8A6420", "disque", "coeur", 1384018035),
    ] },
    Group { name: "Détente", order: Order::Mix, lists: &[
        r("relax", "Mode relax", "Électro douce pour souffler", "#2E7D6B", "vagues", "lune", 1290316405),
        r("chill", "Chill", "Tranquille, sans s’endormir", "#4A628F", "vagues", "casque", 1925105902),
        r("lofi", "Lo-fi", "Des beats calmes en fond", "#56606F", "disque", "casque", 3338949242),
        r("concentration", "Concentration", "Pour travailler sans paroles", "#3D78C2", "damier", "casque", 2269069702),
        r("sommeil", "Sommeil", "Pour s’endormir doucement", "#4A5A8A", "uni", "lune", 733113466),
        r("reveil", "Réveil en douceur", "Pour commencer la journée", "#A87820", "sommets", "soleil", 1996320602),
        r("trajet-du-soir", "Trajet du soir", "Pour rentrer tranquille", "#3F5F9E", "bandes", "lune", 1228632071),
        r("acoustique", "Acoustique", "Les tubes version guitare", "#7A4A2C", "vagues", "note", 9346933942),
        r("jazz", "Jazz café", "Du jazz pour le café", "#8A6420", "disque", "note", 1675392701),
        r("piano", "Piano classique", "Les grands airs au piano", "#4B566B", "barres", "note", 7058646664),
        r("melancolie", "Mélancolie", "Quand ça ne va pas fort", "#35708F", "vagues", "coeur", 1075547691),
        r("amour", "Chansons d’amour", "En français, pour deux", "#983A3A", "uni", "coeur", 1937746042),
    ] },
    Group { name: "Énergie", order: Order::Mix, lists: &[
        r("sport", "Mode sport", "Pour ne rien lâcher", "#B5562B", "sommets", "sport", 12593959543),
        r("soiree", "Soirée", "Pour faire danser tout le monde", "#983A3A", "disque", "eclair", 1061059991),
        r("bonne-humeur", "Bonne humeur", "De la pop qui fait sourire", "#A87820", "vagues", "soleil", 1964085082),
        r("voiture", "En voiture", "À chanter sur la route", "#3D78C2", "sommets", "route", 9608345142),
        r("apero", "Apéro", "Pour recevoir les amis", "#B5562B", "vagues", "soleil", 1857335662),
        r("course", "Course à pied", "Un rythme pour courir", "#4E7F37", "bandes", "sport", 1459249921),
        r("rap-muscu", "Rap muscu", "Du rap français pour s’entraîner", "#56606F", "barres", "sport", 1605267425),
        r("fete", "Party hits", "Des tubes pour danser", "#3F5F9E", "damier", "eclair", 2097558104),
        r("douche", "Sous la douche", "À chanter très fort", "#35708F", "uni", "note", 1601999415),
        r("menage", "Ménage", "Pour que ça aille plus vite", "#2E7D6B", "bandes", "casque", 2018353622),
        r("cuisine", "Cuisine", "Pour préparer à manger", "#7A4A2C", "disque", "soleil", 3064335526),
        r("gaming", "Gaming", "Pour jouer", "#4A5A8A", "damier", "casque", 2298075882),
    ] },
    Group { name: "Époques", order: Order::Mix, lists: &[
        r("annees-80", "Années 80", "Les tubes des années 80", "#8A6420", "bandes", "note", 867825522),
        r("annees-90", "Années 90", "Les tubes des années 90", "#2F6B4F", "damier", "note", 878989033),
        r("annees-2000", "Années 2000", "Les tubes des années 2000", "#3D78C2", "disque", "note", 11837091441),
        r("annees-2010", "Années 2010", "Les tubes des années 2010", "#983A3A", "sommets", "note", 715215865),
        r("annees-70", "Années 70", "Les tubes des années 70", "#B5562B", "vagues", "note", 1470022445),
        r("classiques-francais", "Classiques français", "La variété que tout le monde connaît", "#4A628F", "vagues", "coeur", 1420459465),
        r("france-80", "France 80", "Les tubes français des années 80", "#7A4A2C", "disque", "coeur", 791349661),
    ] },
    // </catalogue>
];

/// La playlist de cet identifiant et l'ordre de ses titres.
pub fn ready(id: &str) -> Option<(&'static Ready, Order)> {
    static ALL: &[Group] = &GROUPS;
    ALL.iter().find_map(|g| Some((g.lists.iter().find(|r| r.id == id)?, g.order)))
}

const FEATURED: usize = 15;
/// Celles de l'accueil : la première de chaque groupe, puis la deuxième…
pub fn featured() -> Vec<&'static Ready> {
    static ALL: &[Group] = &GROUPS;
    (0..FEATURED).flat_map(|i| ALL.iter().filter_map(move |g| g.lists.get(i))).take(FEATURED).collect()
}

const MAX: usize = 50;
/// Les titres du jour, dans l'ordre où ils seront joués.
pub fn ordered(id: &str, order: Order, mut songs: Vec<Song>, day: i64) -> Vec<Song> {
    if order == Order::Mix {
        let seed = format!("{id}:{day}");
        songs.sort_by_cached_key(|s| (noise(&seed, &s.key()) * (1u64 << 53) as f64) as u64); // tri stable
    }
    songs.truncate(MAX);
    songs
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    // Mêmes cas que web/test/ready.test.mjs.
    #[test]
    fn home_mixes_the_groups() {
        assert_eq!(featured().iter().map(|r| r.id).take(7).collect::<Vec<_>>(), ["top-france", "nouveautes", "relax", "sport", "annees-80", "top-monde", "nouveautes-rap"]);
        assert_eq!(featured().len(), 15);
    }

    #[test]
    fn same_order_in_every_app() {
        let songs = |n: usize| (0..n).map(|i| Song { title: format!("T{i}"), short: String::new(), artist: "É".into(), image: None }).collect::<Vec<_>>();
        let names = |l: Vec<Song>| l.into_iter().map(|s| s.title).collect::<Vec<_>>();
        assert_eq!(names(ordered("top-france", Order::Top, songs(4), 20_000)), ["T0", "T1", "T2", "T3"]);
        assert_eq!(names(ordered("relax", Order::Mix, songs(6), 20_000)), ["T3", "T1", "T5", "T4", "T2", "T0"]);
        assert_eq!(ordered("relax", Order::Mix, songs(100), 20_000).len(), 50);
    }

    #[test]
    fn covers_are_drawn() {
        let all: Vec<&Ready> = GROUPS.iter().flat_map(|g| g.lists).collect();
        assert_eq!(all.iter().map(|r| r.id).collect::<HashSet<_>>().len(), all.len());
        for r in all {
            let color = crate::playlists::parse_hex(r.color).unwrap();
            let img = crate::playlists::draw(&r.cover(), 64).unwrap();
            assert!(img.pixels().iter().any(|p| *p == color), "{}", r.id);
            assert_eq!(ready(r.id).unwrap().0.deezer, r.deezer);
        }
    }
}
