package com.ttroyal.mamusique.reco

import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.ArtistNames
import com.ttroyal.mamusique.api.Track
import kotlin.math.floor
import kotlin.math.pow
import kotlin.math.tanh

/*
 * Algorithme de recommandation, sans réseau ni Android. Même calcul que pc/src/reco/algo.rs et
 * web/public/js/reco.js : toute modification ici doit être reportée là-bas.
 */

/** Réglages de l'algorithme. */
object RecoConfig {
    /**
     * Part de découvertes (titres jamais écoutés) dans les mix et la suite automatique quand rien n'est
     * choisi dans les réglages. Le reste : valeurs sûres.
     */
    const val DISCOVERY_SHARE = 0.30
    const val MIX_SIZE = 30
    const val RADIO_SIZE = 10
    const val WEEKLY_SIZE = 25
    /** En dessous, une playlist de la semaine n'est pas proposée. */
    const val WEEKLY_MIN = 10
    const val MAX_PER_ARTIST = 3
    /** Artistes proches demandés pour chaque mix d'artiste. */
    const val NEAR_ARTISTS = 6
    /** Une écoute compte moitié moins au bout de ce nombre de jours. */
    const val HALF_LIFE_DAYS = 30.0
    /** Une découverte proposée ne revient pas avant ce délai ; une valeur sûre est seulement repoussée. */
    const val DISCOVERY_REST_DAYS = 7
    /** Une valeur sûre déjà proposée, ou un titre déjà écouté, revient peu à peu au bout de ces délais. */
    const val FAMILIAR_REST_DAYS = 7.0
    const val HEARD_REST_DAYS = 14.0
    /** Part du hasard dans la note : assez pour que les titres les mieux notés ne sortent pas à chaque fois. */
    const val CHANCE = 0.6
    /** Un titre aimé pas entendu depuis ce délai est un « titre oublié » à ressortir. */
    const val FORGOTTEN_DAYS = 21.0
    /** Poids du style (pour une découverte) et du moment (pour tous) dans la note : voir [Fit]. */
    const val STYLE = 0.3
    const val MOMENT = 0.35
}

/** done : écouté jusqu'au bout ; skip : bouton suivant ; stop : autre titre ou autre liste choisie. */
enum class End { DONE, SKIP, STOP }

/** [car] : écouté en voiture, par Android Auto. [playlist] : celle d'où vient le titre. */
class Listen(val track: Track, val at: Long, val played: Double, val duration: Double, val end: End, val car: Boolean = false, val playlist: String? = null) {
    private val ratio get() = if (duration > 0) (played / duration).coerceIn(0.0, 1.0) else if (end == End.DONE) 1.0 else 0.0

    /** Passé dans les 30 premières secondes. */
    val earlySkip get() = end == End.SKIP && played < 30 && ratio < 0.5

    /** Ce que l'écoute dit de tes goûts : de -1 (passé vite) à 1 (écouté en entier). */
    val weight: Double
        get() = when {
            ratio >= 0.8 -> 1.0
            end == End.DONE && ratio >= 0.5 -> 1.0
            // Moins de 3 s : tu cherchais sans doute un autre titre, ça compte peu.
            earlySkip -> if (played < 3) -0.3 else -1.0
            ratio < 0.3 -> 0.0
            else -> 0.6 * ratio
        }
}

/** Artiste principal d'un titre, pour comparer. */
fun mainArtist(t: Track): String = ArtistNames.split(t.artist).first().lowercase()

/** Hasard stable : même graine et même id, même valeur entre 0 et 1 sur les deux apps. */
fun noise(seed: String, id: String): Double {
    var h = -0x340d631b7bdddcdbL // FNV-1a 64
    for (b in "$seed:$id".toByteArray()) h = (h xor (b.toLong() and 0xff)) * 0x100000001b3L
    h = (h xor (h ushr 33)) * -0xae502812aa7333L
    h = h xor (h ushr 33)
    return (h ushr 11).toDouble() / (1L shl 53).toDouble()
}

/** 1 juste après, 0 une fois le délai passé. */
private fun tired(days: Double, rest: Double) = maxOf(0.0, 1 - maxOf(0.0, days) / rest)

/** Ce que le serveur sait de tes goûts pour un artiste, de -1 à 1 (server/src/taste.rs). */
class Fit(val style: Double, val moment: Double)

/** Tes goûts, calculés à partir des écoutes, des likes, des tops et des « Je n'aime pas ». */
class Profile(
    listens: List<Listen>,
    private val disliked: Set<String>,
    dislikedTracks: List<Track>,
    liked: List<Track>,
    top: List<Track>,
    topArtists: List<Artist>,
    recent: List<Track>,
    private val now: Long,
) {
    val known = LinkedHashMap<String, Track>()
    /** Par artiste. */
    var fits: Map<String, Fit> = emptyMap()
    private val rawTrack = HashMap<String, Double>()
    private val rawArtist = HashMap<String, Double>()
    private val heard = HashMap<String, Long>()

    init {
        for (l in listens) {
            val w = l.weight * 0.5.pow(days(l.at).coerceAtLeast(0.0) / RecoConfig.HALF_LIFE_DAYS)
            track(l.track, w)
            artists(l.track, w)
            heard[l.track.id] = maxOf(heard[l.track.id] ?: 0L, l.at)
        }
        val likes = HashMap<String, Int>()
        for (t in liked) {
            track(t, 1.2)
            // Au-delà de 6 likes, un artiste ne prend pas plus de poids.
            val n = (likes[mainArtist(t)] ?: 0) + 1
            likes[mainArtist(t)] = n
            if (n <= 6) artists(t, 0.5)
        }
        for (t in top) { track(t, 1.0); artists(t, 0.3) }
        for (t in recent) { track(t, 0.2); artists(t, 0.2) }
        topArtists.forEachIndexed { i, a -> artist(a.name, 1.5 - i.toDouble() / topArtists.size) }
        for (t in dislikedTracks) if (t.artist.isNotEmpty()) artists(t, -1.5)
    }

    private fun days(at: Long) = (now - at) / 86_400_000.0
    private fun track(t: Track, w: Double) {
        if (t.id.isEmpty()) return
        known.putIfAbsent(t.id, t)
        rawTrack[t.id] = (rawTrack[t.id] ?: 0.0) + w
    }
    private fun artist(name: String, w: Double) {
        val k = name.lowercase()
        rawArtist[k] = (rawArtist[k] ?: 0.0) + w
    }
    private fun artists(t: Track, w: Double) = ArtistNames.split(t.artist).forEach { artist(it, w) }

    fun trackScore(id: String) = tanh((rawTrack[id] ?: 0.0) / 2)
    fun artistScore(t: Track) = nameScore(mainArtist(t))
    private fun nameScore(name: String) = tanh((rawArtist[name] ?: 0.0) / 4)

    /** Les artistes proches à mettre dans un mix : ceux que tu écoutes, puis ceux de tes styles, sans ceux que tu rejettes. */
    fun closest(related: List<Artist>, seed: String): List<Artist> =
        related.filter { nameScore(it.name.lowercase()) >= -0.5 }
            .associateWith { a ->
                val own = nameScore(a.name.lowercase())
                (if (own > 0) 1 + own else fits[a.name.lowercase()]?.style ?: 0.0) + 0.2 * noise(seed, a.id)
            }
            .entries.sortedWith(compareByDescending<Map.Entry<Artist, Double>> { it.value }.thenBy { it.key.id })
            .take(RecoConfig.NEAR_ARTISTS).map { it.key }

    /** Jamais proposé : « Je n'aime pas », titre passé trop souvent, artiste rejeté. */
    fun rejected(t: Track) = t.id.isEmpty() || t.id in disliked || trackScore(t.id) < -0.3 || artistScore(t) < -0.5

    /** Note d'un candidat. [prior] : confiance dans la source (proximité avec le point de départ). */
    fun score(t: Track, prior: Double, seed: String): Double {
        var s = prior + 0.5 * artistScore(t) + RecoConfig.CHANCE * noise(seed, t.id)
        fits[mainArtist(t)]?.let { s += RecoConfig.MOMENT * it.moment + if (t.id in known) 0.0 else RecoConfig.STYLE * it.style }
        if (t.id in known) {
            val ts = trackScore(t.id)
            s += ts
            val d = heard[t.id]?.let(::days)
            if (ts > 0.3 && (d == null || d > RecoConfig.FORGOTTEN_DAYS)) s += 0.25
            if (d != null) s -= 1.2 * tired(d, RecoConfig.HEARD_REST_DAYS)
        }
        return s
    }

    /** Aimé et pas entendu depuis longtemps. */
    fun forgotten(t: Track) = trackScore(t.id) > 0.3 && (heard[t.id]?.let(::days) ?: Double.MAX_VALUE) > RecoConfig.FORGOTTEN_DAYS

    /**
     * Artistes dont partir : ceux que SB'Music classe en tête s'il donne leur identifiant, complétés par
     * tes préférés d'après tes titres, connus seulement par leur nom (`name:…`).
     */
    fun bestArtists(ranked: List<Artist>, n: Int = 10): List<Artist> {
        val out = ranked.take(n)
        if (out.size >= 3) return out
        val seen = out.mapTo(HashSet()) { it.name.lowercase() }
        val more = known.values.filter { mainArtist(it).isNotEmpty() && !rejected(it) && seen.add(mainArtist(it)) }
            .sortedWith(compareByDescending<Track> { artistScore(it) }.thenBy { mainArtist(it) })
        return out + more.take(n - out.size).map { ArtistNames.split(it.artist).first() }.map { Artist("name:$it", it) }
    }

    /** Titres dont partir pour demander des recommandations : les mieux notés, avec un tirage selon [seed]. */
    fun seeds(n: Int, seed: String, avoid: Set<String> = emptySet()): List<Track> =
        known.values.filter { !rejected(it) && trackScore(it.id) > 0 && mainArtist(it) !in avoid }
            .sortedWith(compareByDescending<Track> { trackScore(it.id) + 0.8 * noise(seed, it.id) }.thenBy { it.id })
            .take(n)
}

class Candidate(val track: Track, val prior: Double)

private fun wantsNew(i: Int, share: Double) = floor((i + 1) * share + 1e-9) > floor(i * share + 1e-9)

/**
 * Ordre de lecture des titres choisis : au hasard, pour que la liste ne s'ouvre pas toujours sur les
 * mieux notés. Les découvertes restent réparties et un artiste ne se suit pas lui-même.
 */
private fun arrange(p: Profile, picked: List<Track>, seed: String, share: Double, previous: String?): List<Track> {
    val rest = picked.sortedWith(compareBy<Track> { noise("$seed:ordre", it.id) }.thenBy { it.id }).toMutableList()
    val left = HashMap<String, Int>()
    for (t in rest) left[mainArtist(t)] = (left[mainArtist(t)] ?: 0) + 1
    val out = ArrayList<Track>()
    var last = previous
    while (rest.isNotEmpty()) {
        val fresh = wantsNew(out.size, share)
        fun find(ok: (Track) -> Boolean) = rest.firstOrNull { mainArtist(it) != last && ok(it) }
        // Un artiste qui remplit plus de la moitié du reste passe d'abord, sinon il finirait par se suivre.
        val t = find { left.getValue(mainArtist(it)) * 2 > rest.size } ?: find { (it.id in p.known) != fresh } ?: find { true } ?: rest.first()
        rest.remove(t)
        val artist = mainArtist(t)
        left[artist] = left.getValue(artist) - 1
        last = artist
        out += t
    }
    return out
}

/**
 * Choisit [size] titres : dosage découvertes / valeurs sûres, jamais deux fois de suite le même
 * artiste, au plus [RecoConfig.MAX_PER_ARTIST] titres par artiste tant qu'il y a du choix.
 * [proposed] : il y a combien de jours chaque titre a été proposé. [previous] : artiste du titre d'avant.
 */
fun compose(
    p: Profile,
    candidates: List<Candidate>,
    size: Int,
    seed: String,
    share: Double = RecoConfig.DISCOVERY_SHARE,
    proposed: Map<String, Int> = emptyMap(),
    exclude: Set<String> = emptySet(),
    avoidArtists: Set<String> = emptySet(),
    previous: String? = null,
    onceIfNew: Boolean = false,
): List<Track> {
    class Ranked(val t: Track, val artist: String, val score: Double)

    val best = LinkedHashMap<String, Candidate>()
    for (c in candidates) if ((best[c.track.id]?.prior ?: -1.0) < c.prior) best[c.track.id] = c
    val names = HashSet<String>()
    val ranked = best.values
        .filter { !p.rejected(it.track) && it.track.id !in exclude && mainArtist(it.track) !in avoidArtists }
        .map {
            val rest = if (it.track.id in p.known) 1.5 * tired((proposed[it.track.id] ?: 99).toDouble(), RecoConfig.FAMILIAR_REST_DAYS) else 0.0
            Ranked(it.track, mainArtist(it.track), p.score(it.track, it.prior, seed) - rest)
        }
        .sortedWith(compareByDescending<Ranked> { it.score }.thenBy { it.t.id })
        // Le même morceau existe souvent sous plusieurs ids (single, album…).
        .filter { names.add(it.t.title.lowercase() + "|" + it.artist) }
    val (familiar, unknown) = ranked.partition { it.t.id in p.known }
    val (stale, discovery) = unknown.partition { (proposed[it.t.id] ?: 99) < RecoConfig.DISCOVERY_REST_DAYS }

    val out = ArrayList<Track>()
    val used = HashSet<String>()
    val count = HashMap<String, Int>()
    var last = previous
    while (out.size < size) {
        val order = if (wantsNew(out.size, share)) listOf(discovery, familiar, stale) else listOf(familiar, discovery, stale)
        fun room(r: Ranked, max: Int) = (count[r.artist] ?: 0) < if (onceIfNew && p.artistScore(r.t) <= 0) 1 else max
        fun pick(max: Int, adjacent: Boolean) = order.firstNotNullOfOrNull { l ->
            l.firstOrNull { it.t.id !in used && (adjacent || it.artist != last) && room(it, max) }
        }
        val c = pick(RecoConfig.MAX_PER_ARTIST, false) ?: pick(Int.MAX_VALUE, false)
            ?: (if (out.isEmpty()) pick(Int.MAX_VALUE, true) else null) ?: break
        used += c.t.id
        count[c.artist] = (count[c.artist] ?: 0) + 1
        last = c.artist
        out += c.t
    }
    return arrange(p, out, seed, share, previous)
}

/** Ce qu'on a trouvé autour d'un artiste préféré : ses titres phares, ceux d'artistes proches, des recommandations. */
class Near(val artist: Artist, val own: List<Track>, val close: List<Track>, val recs: List<Track>)

/** Une playlist proposée pour la semaine. [image] : adresse, ou cover dessinée (voir PlaylistCovers). */
data class Weekly(val id: String, val name: String, val about: String, val image: String?, val tracks: List<Track>)

/**
 * Les playlists de la semaine. [before] : ids des découvertes de la semaine d'avant.
 * [share] : part de découvertes des mix d'artiste. Celles qui seraient trop courtes sont laissées de côté.
 */
fun weekly(p: Profile, near: List<Near>, recs: List<Track>, recent: List<Track>, before: Set<String>, seed: String, share: Double = RecoConfig.DISCOVERY_SHARE): List<Weekly> {
    fun ids(l: List<Track>) = l.mapTo(HashSet()) { it.id }
    fun make(id: String, candidates: List<Candidate>, share: Double, exclude: Set<String>, onceIfNew: Boolean = false) =
        compose(p, candidates, RecoConfig.WEEKLY_SIZE, "$seed:$id", share, exclude = exclude, onceIfNew = onceIfNew)

    val around = near.flatMap { it.close + it.recs }.map { Candidate(it, 0.35) }
    val fresh = make("decouvertes", (recs.map { Candidate(it, 0.5) } + around).filter { it.track.id !in p.known }, 1.0, before)
    val taken = ids(fresh)

    val mixes = near.mapIndexed { i, n ->
        val id = "artiste-${i + 1}"
        val me = n.artist.name.lowercase()
        val names = n.close.mapTo(hashSetOf(me), ::mainArtist)
        val tracks = make(
            id,
            n.own.map { Candidate(it, 1.0) } + p.known.values.filter { mainArtist(it) in names }.map { Candidate(it, 0.8) } +
                n.close.map { Candidate(it, 0.6) } + n.recs.map { Candidate(it, 0.5) },
            share, taken, onceIfNew = true,
        )
        val others = tracks.filter { mainArtist(it) != me }.distinctBy(::mainArtist).take(2).map { ArtistNames.split(it.artist).first() }
        Weekly(
            id, "Mix ${n.artist.name}",
            if (others.isEmpty()) "Autour de ${n.artist.name}" else "Avec ${others.joinToString(", ")} et d’autres",
            n.artist.image ?: tracks.firstNotNullOfOrNull { it.thumbnail }, tracks,
        )
    }

    val loved = p.known.values.filter { p.trackScore(it.id) > 0.3 }
    val favorites = make("favoris", loved.map { Candidate(it, 4 * p.trackScore(it.id)) }, 0.0, emptySet())
    val again = make("redecouvrir", loved.filter(p::forgotten).map { Candidate(it, 0.0) }, 0.0, ids(favorites) + ids(recent))
    return (
        listOf(Weekly("decouvertes", "Découvertes", "Des titres nouveaux pour toi", "drawn:bandes:eclair:#2E7D6B", fresh)) + mixes +
            Weekly("favoris", "Tes favoris du moment", "Ce que tu aimes et écoutes le plus", "drawn:vagues:coeur:#983A3A", favorites) +
            Weekly("redecouvrir", "À redécouvrir", "Des titres aimés, pas écoutés récemment", "drawn:disque:lune:#4A5A8A", again)
        ).filter { it.tracks.size >= RecoConfig.WEEKLY_MIN }
}
