package com.ttroyal.mamusique.reco

import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.ArtistNames
import com.ttroyal.mamusique.api.Track
import kotlin.math.floor
import kotlin.math.pow
import kotlin.math.tanh

/*
 * Algorithme de recommandation, sans réseau ni Android. Même calcul que pc/src/reco/algo.rs :
 * toute modification ici doit être reportée là-bas.
 */

/** Réglages de l'algorithme. */
object RecoConfig {
    /** Part de découvertes (titres jamais écoutés) dans le mix et la suite automatique. Le reste : valeurs sûres. */
    const val DISCOVERY_SHARE = 0.30
    const val MIX_SIZE = 30
    const val RADIO_SIZE = 10
    const val MAX_PER_ARTIST = 3
    /** Une écoute compte moitié moins au bout de ce nombre de jours. */
    const val HALF_LIFE_DAYS = 30.0
    /** Une découverte proposée ne revient pas avant ce délai ; une valeur sûre est seulement repoussée. */
    const val DISCOVERY_REST_DAYS = 7
    const val FAMILIAR_REST_DAYS = 3
    /** Un titre aimé pas entendu depuis ce délai est un « titre oublié » à ressortir. */
    const val FORGOTTEN_DAYS = 21.0
}

/** done : écouté jusqu'au bout ; skip : bouton suivant ; stop : autre titre ou autre liste choisie. */
enum class End { DONE, SKIP, STOP }

class Listen(val track: Track, val at: Long, val played: Double, val duration: Double, val end: End) {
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
    fun artistScore(t: Track) = tanh((rawArtist[mainArtist(t)] ?: 0.0) / 4)

    /** Jamais proposé : « Je n'aime pas », titre passé trop souvent, artiste rejeté. */
    fun rejected(t: Track) = t.id.isEmpty() || t.id in disliked || trackScore(t.id) < -0.3 || artistScore(t) < -0.5

    /** Note d'un candidat. [prior] : confiance dans la source (proximité avec le point de départ). */
    fun score(t: Track, prior: Double, seed: String): Double {
        var s = prior + 0.5 * artistScore(t) + 0.35 * noise(seed, t.id)
        if (t.id in known) {
            val ts = trackScore(t.id)
            s += ts
            val d = heard[t.id]?.let(::days)
            if (ts > 0.3 && (d == null || d > RecoConfig.FORGOTTEN_DAYS)) s += 0.25
            if (d != null && d < 1) s -= 0.6 else if (d != null && d < 3) s -= 0.3
        }
        return s
    }

    /** Titres dont partir pour demander des recommandations : les mieux notés, avec un tirage selon [seed]. */
    fun seeds(n: Int, seed: String, avoid: Set<String> = emptySet()): List<Track> =
        known.values.filter { !rejected(it) && trackScore(it.id) > 0 && mainArtist(it) !in avoid }
            .sortedWith(compareByDescending<Track> { trackScore(it.id) + 0.8 * noise(seed, it.id) }.thenBy { it.id })
            .take(n)
}

class Candidate(val track: Track, val prior: Double)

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
): List<Track> {
    class Ranked(val t: Track, val artist: String, val score: Double)

    val best = LinkedHashMap<String, Candidate>()
    for (c in candidates) if ((best[c.track.id]?.prior ?: -1.0) < c.prior) best[c.track.id] = c
    val names = HashSet<String>()
    val ranked = best.values
        .filter { !p.rejected(it.track) && it.track.id !in exclude && mainArtist(it.track) !in avoidArtists }
        .map {
            val rest = it.track.id in p.known && (proposed[it.track.id] ?: 99) < RecoConfig.FAMILIAR_REST_DAYS
            Ranked(it.track, mainArtist(it.track), p.score(it.track, it.prior, seed) - if (rest) 1.5 else 0.0)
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
        val i = out.size
        val wantsNew = floor((i + 1) * share + 1e-9) > floor(i * share + 1e-9)
        val order = if (wantsNew) listOf(discovery, familiar, stale) else listOf(familiar, discovery, stale)
        fun pick(max: Int, adjacent: Boolean) = order.firstNotNullOfOrNull { l ->
            l.firstOrNull { it.t.id !in used && (adjacent || it.artist != last) && (count[it.artist] ?: 0) < max }
        }
        val c = pick(RecoConfig.MAX_PER_ARTIST, false) ?: pick(Int.MAX_VALUE, false)
            ?: (if (out.isEmpty()) pick(Int.MAX_VALUE, true) else null) ?: break
        used += c.t.id
        count[c.artist] = (count[c.artist] ?: 0) + 1
        last = c.artist
        out += c.t
    }
    return out
}
