package com.ttroyal.mamusique.api

import com.ttroyal.mamusique.reco.noise

/** Ordre des titres : [TOP], un classement numéroté ; [KEEP], celui de Deezer ; [MIX], tiré au sort chaque jour. */
enum class ReadyOrder { TOP, KEEP, MIX }

/** Playlist toute prête. [deezer] : la playlist publique d'où viennent ses titres. */
class Ready(val id: String, val name: String, val about: String, val color: String, motif: String, icon: String, val deezer: Long) {
    val cover = "drawn:$motif:$icon:$color"
}

class ReadyGroup(val name: String, val order: ReadyOrder, val lists: List<Ready>)

/**
 * Playlists toutes prêtes : top France, nouveautés, mode relax… Les titres viennent de playlists
 * publiques de Deezer, tenues à jour par ses équipes, et sont cherchés sur SB'Music au moment de les
 * jouer. Même liste et mêmes règles que pc/src/ready.rs et web/public/js/ready.js : les modifier ensemble.
 */
object ReadyLists {
    val GROUPS = listOf(
        // <catalogue>
        ReadyGroup("Classements", ReadyOrder.TOP, listOf(
            Ready("top-france", "Top France", "Les plus écoutés en France", "#3D78C2", "barres", "note", 1109890291L),
            Ready("top-monde", "Top Monde", "Les plus écoutés dans le monde", "#2E7D6B", "disque", "note", 3155776842L),
            Ready("tendances", "Tendances TikTok", "Ce qui tourne en ce moment", "#983A3A", "bandes", "eclair", 1589484015L),
            Ready("top-usa", "Top USA", "Les plus écoutés aux États-Unis", "#4A5A8A", "barres", "note", 1313621735L),
            Ready("top-uk", "Top Royaume-Uni", "Les plus écoutés au Royaume-Uni", "#7A4A2C", "barres", "note", 1111142221L),
            Ready("top-belgique", "Top Belgique", "Les plus écoutés en Belgique", "#A87820", "barres", "note", 1266968331L),
            Ready("top-espagne", "Top Espagne", "Les plus écoutés en Espagne", "#B5562B", "barres", "note", 1116190041L),
        )),
        ReadyGroup("Nouveautés", ReadyOrder.KEEP, listOf(
            Ready("nouveautes", "Nouveautés", "Les sorties du vendredi", "#4E7F37", "sommets", "eclair", 1478649355L),
            Ready("nouveautes-rap", "Nouveautés rap", "Le rap français du moment", "#983A3A", "damier", "eclair", 1071669561L),
            Ready("nouveautes-electro", "Nouveautés électro", "Les derniers sons électro", "#3F5F9E", "bandes", "eclair", 2143562442L),
            Ready("nouveautes-chanson", "Nouveautés chanson", "La chanson française d’aujourd’hui", "#35708F", "vagues", "eclair", 957995855L),
            Ready("rnb", "R&B du moment", "Les hits R&B en France", "#8A6420", "disque", "coeur", 1384018035L),
        )),
        ReadyGroup("Détente", ReadyOrder.MIX, listOf(
            Ready("relax", "Mode relax", "Électro douce pour souffler", "#2E7D6B", "vagues", "lune", 1290316405L),
            Ready("chill", "Chill", "Tranquille, sans s’endormir", "#4A628F", "vagues", "casque", 1925105902L),
            Ready("lofi", "Lo-fi", "Des beats calmes en fond", "#56606F", "disque", "casque", 3338949242L),
            Ready("concentration", "Concentration", "Pour travailler sans paroles", "#3D78C2", "damier", "casque", 2269069702L),
            Ready("sommeil", "Sommeil", "Pour s’endormir doucement", "#4A5A8A", "uni", "lune", 733113466L),
            Ready("reveil", "Réveil en douceur", "Pour commencer la journée", "#A87820", "sommets", "soleil", 1996320602L),
            Ready("trajet-du-soir", "Trajet du soir", "Pour rentrer tranquille", "#3F5F9E", "bandes", "lune", 1228632071L),
            Ready("acoustique", "Acoustique", "Les tubes version guitare", "#7A4A2C", "vagues", "note", 9346933942L),
            Ready("jazz", "Jazz café", "Du jazz pour le café", "#8A6420", "disque", "note", 1675392701L),
            Ready("piano", "Piano classique", "Les grands airs au piano", "#4B566B", "barres", "note", 7058646664L),
            Ready("melancolie", "Mélancolie", "Quand ça ne va pas fort", "#35708F", "vagues", "coeur", 1075547691L),
            Ready("amour", "Chansons d’amour", "En français, pour deux", "#983A3A", "uni", "coeur", 1937746042L),
        )),
        ReadyGroup("Énergie", ReadyOrder.MIX, listOf(
            Ready("sport", "Mode sport", "Pour ne rien lâcher", "#B5562B", "sommets", "sport", 12593959543L),
            Ready("soiree", "Soirée", "Pour faire danser tout le monde", "#983A3A", "disque", "eclair", 1061059991L),
            Ready("bonne-humeur", "Bonne humeur", "De la pop qui fait sourire", "#A87820", "vagues", "soleil", 1964085082L),
            Ready("voiture", "En voiture", "À chanter sur la route", "#3D78C2", "sommets", "route", 9608345142L),
            Ready("apero", "Apéro", "Pour recevoir les amis", "#B5562B", "vagues", "soleil", 1857335662L),
            Ready("course", "Course à pied", "Un rythme pour courir", "#4E7F37", "bandes", "sport", 1459249921L),
            Ready("rap-muscu", "Rap muscu", "Du rap français pour s’entraîner", "#56606F", "barres", "sport", 1605267425L),
            Ready("fete", "Party hits", "Des tubes pour danser", "#3F5F9E", "damier", "eclair", 2097558104L),
            Ready("douche", "Sous la douche", "À chanter très fort", "#35708F", "uni", "note", 1601999415L),
            Ready("menage", "Ménage", "Pour que ça aille plus vite", "#2E7D6B", "bandes", "casque", 2018353622L),
            Ready("cuisine", "Cuisine", "Pour préparer à manger", "#7A4A2C", "disque", "soleil", 3064335526L),
            Ready("gaming", "Gaming", "Pour jouer", "#4A5A8A", "damier", "casque", 2298075882L),
        )),
        ReadyGroup("Époques", ReadyOrder.MIX, listOf(
            Ready("annees-80", "Années 80", "Les tubes des années 80", "#8A6420", "bandes", "note", 867825522L),
            Ready("annees-90", "Années 90", "Les tubes des années 90", "#2F6B4F", "damier", "note", 878989033L),
            Ready("annees-2000", "Années 2000", "Les tubes des années 2000", "#3D78C2", "disque", "note", 11837091441L),
            Ready("annees-2010", "Années 2010", "Les tubes des années 2010", "#983A3A", "sommets", "note", 715215865L),
            Ready("annees-70", "Années 70", "Les tubes des années 70", "#B5562B", "vagues", "note", 1470022445L),
            Ready("classiques-francais", "Classiques français", "La variété que tout le monde connaît", "#4A628F", "vagues", "coeur", 1420459465L),
            Ready("france-80", "France 80", "Les tubes français des années 80", "#7A4A2C", "disque", "coeur", 791349661L),
        )),
        // </catalogue>
    )

    fun find(id: String): Ready? = GROUPS.firstNotNullOfOrNull { g -> g.lists.firstOrNull { it.id == id } }
    fun orderOf(r: Ready): ReadyOrder = GROUPS.first { r in it.lists }.order

    private const val FEATURED = 15

    /** Celles de l'accueil : la première de chaque groupe, puis la deuxième… */
    val featured: List<Ready> = (0 until FEATURED).flatMap { i -> GROUPS.mapNotNull { it.lists.getOrNull(i) } }.take(FEATURED)

    private const val MAX = 50

    /** Les titres du jour, dans l'ordre où ils seront joués. */
    fun ordered(r: Ready, songs: List<Song>, day: Long): List<Song> =
        (if (orderOf(r) == ReadyOrder.MIX) songs.sortedBy { noise("${r.id}:$day", "${it.title}|${it.artist}") } else songs).take(MAX)
}
