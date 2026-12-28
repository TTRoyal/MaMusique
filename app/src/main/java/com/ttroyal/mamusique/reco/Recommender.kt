package com.ttroyal.mamusique.reco

import android.content.Context
import android.util.Log
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.ArtistNames
import com.ttroyal.mamusique.api.Dislikes
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.auto.CarLink
import com.ttroyal.mamusique.server.MaServer
import com.ttroyal.mamusique.server.ServerException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.time.LocalDate
import java.time.ZoneId

/** Mix du jour. [fromApi] : contient des recommandations de SB'Music ; [note] : pourquoi il n'y en a pas. */
class Mix(val tracks: List<Track>, val fromApi: Boolean, val note: String? = null)

/**
 * Va chercher les candidats (recommandations, artistes proches, likes, tops, écoutes) puis
 * laisse [compose] choisir. Sert au mix du jour (accueil, Android Auto),
 * aux playlists de la semaine et à la suite automatique.
 */
class Recommender(context: Context, private val api: SbApi, private val server: MaServer) {
    private class Library(val liked: List<Track>, val top: List<Track>, val artists: List<Artist>, val recent: List<Track>, val at: Long)

    private val store = MixStore(context)
    private val weekStore = WeekStore(context)
    private val mixLock = Mutex()
    private val weekLock = Mutex()
    private val libraryLock = Mutex()
    private var library: Library? = null

    /** Likes, tops et écoutes récentes, relus au plus toutes les 30 min (limite de 40 requêtes / 30 s). */
    private suspend fun library(): Library = libraryLock.withLock {
        library?.takeIf { System.currentTimeMillis() - it.at < 30 * 60_000 } ?: coroutineScope {
            val liked = async { runCatching { api.likedTracks() } }
            val top = async { runCatching { api.topTracks() } }
            val artists = async { runCatching { api.topArtists() } }
            val recent = async { runCatching { api.recentlyPlayed() } }
            Library(
                liked.await().getOrDefault(emptyList()), top.await().getOrDefault(emptyList()),
                artists.await().getOrDefault(emptyList()), recent.await().getOrDefault(emptyList()),
                System.currentTimeMillis(),
            ).also { if (liked.await().isSuccess && top.await().isSuccess) library = it }
        }
    }

    private suspend fun profile(lib: Library): Profile {
        val log = withContext(Dispatchers.IO) { EventLog.read() }
        val disliked = Dislikes.ids.value
        return Profile(
            log.listens, disliked, log.dislikedTracks.filter { it.id in disliked },
            lib.liked, lib.top, lib.artists, lib.recent, System.currentTimeMillis(),
        )
    }

    /**
     * Demande au serveur ce que tes écoutes disent des artistes de [tracks], par style et par moment
     * (`now`, `today` ou `any`). Sans réponse, on choisit sans.
     */
    private suspend fun learn(p: Profile, tracks: List<Track>, moment: String, names: List<String> = emptyList()) {
        val artists = (names.asSequence() + (tracks.asSequence() + p.known.values).map(::mainArtist)).distinct().take(1500).toList()
        val body = JSONObject().put("artists", JSONArray(artists)).put("when", moment).put("car", CarLink.connected).put("tz", ZoneId.systemDefault().id)
        try {
            val found = withTimeoutOrNull(10_000) { server.call("POST", "/v1/tastes", body) }?.getJSONObject("artists") ?: return
            p.fits = found.keys().asSequence().associateWith { a -> found.getJSONArray(a).let { Fit(it.getDouble(0), it.getDouble(1)) } }
        } catch (e: ServerException) {
            Log.w("Recommender", "goûts", e)
        } catch (e: JSONException) {
            Log.w("Recommender", "goûts", e)
        }
    }

    private fun usable(id: String?) = !id.isNullOrEmpty() && !ArtistNames.isByName(id)

    /** Titres phares de deux artistes proches de chacun de [ids]. */
    private suspend fun nearArtists(ids: List<String>, seed: String): List<Track> = coroutineScope {
        val near = ids.map { id -> async { runCatching { api.relatedArtists(id) }.getOrDefault(emptyList()) } }.awaitAll()
            .flatMap { l -> l.filter { usable(it.id) }.sortedBy { noise(seed, it.id) }.take(2) }.distinctBy { it.id }
        topTracks(near)
    }
    private suspend fun topTracks(artists: List<Artist>): List<Track> = coroutineScope {
        artists.map { a -> async { runCatching { api.artistTopTracks(a.id) }.getOrDefault(emptyList()) } }.awaitAll().flatten()
    }

    /** Titres des artistes proches de [id] qui te vont le mieux. */
    private suspend fun closeTracks(p: Profile, id: String, seed: String): List<Track> {
        val related = runCatching { api.relatedArtists(id) }.getOrDefault(emptyList()).filter { usable(it.id) }.distinctBy { it.id }
        if (related.isEmpty()) return emptyList()
        learn(p, emptyList(), "any", related.map { it.name.lowercase() })
        return topTracks(p.closest(related, seed))
    }

    /** Appel au serveur sans faire attendre l'affichage : null s'il ne répond pas vite. */
    private suspend fun remoteMix(method: String, day: Long, body: JSONObject? = null): RemoteMix = try {
        withTimeoutOrNull(5_000) {
            val o = server.call(method, "/v1/mix/$day", body)
            val a = o.getJSONArray("tracks")
            RemoteMix(Mix((0 until a.length()).map { trackFrom(a.getJSONObject(it)) }, o.optBoolean("fromApi")).takeIf { it.tracks.isNotEmpty() }, true)
        } ?: RemoteMix(null, false)
    } catch (e: ServerException) {
        RemoteMix(null, e.status == 404)
    } catch (e: JSONException) {
        RemoteMix(null, false)
    }

    /** [mix] null et [reached] : personne n'a encore envoyé de mix ce jour-là. */
    private class RemoteMix(val mix: Mix?, val reached: Boolean)

    private var retryShareAt = 0L

    /** Propose ce mix au serveur, qui rend celui du jour : le premier arrivé, peut-être celui du PC. */
    private suspend fun share(day: Long, m: Mix): Mix? {
        if (System.currentTimeMillis() < retryShareAt) return null
        val body = JSONObject().put("day", day).put("fromApi", m.fromApi).put("tracks", JSONArray(m.tracks.map { it.toJson() }))
        return remoteMix("PUT", day, body).mix.also { if (it == null) retryShareAt = System.currentTimeMillis() + 60_000 }
    }

    /** Le mix du jour : le même toute la journée et sur tous tes appareils, un nouveau le lendemain. */
    suspend fun mix(): Mix = mixLock.withLock {
        val day = LocalDate.now().toEpochDay()
        val saved = withContext(Dispatchers.IO) { store.load() }
        val before = saved?.proposed.orEmpty().filterValues { it != day && day - it < RecoConfig.DISCOVERY_REST_DAYS }
        suspend fun keep(m: Mix, shared: Boolean): Mix {
            withContext(Dispatchers.IO) { store.save(MixStore.Saved(day, m.fromApi, m.tracks, before + m.tracks.associate { it.id to day }, shared)) }
            return Mix(Dislikes.filter(m.tracks), m.fromApi)
        }
        if (saved != null && saved.day == day) {
            val mine = Mix(saved.tracks, saved.fromApi)
            if (!saved.shared) share(day, mine)?.let { return@withLock keep(it, true) }
            return@withLock Mix(Dislikes.filter(mine.tracks), mine.fromApi)
        }
        val remote = remoteMix("GET", day)
        remote.mix?.let { return@withLock keep(it, true) }

        val (mine, complete) = compute(day, before)
        // SB'Music injoignable : on ne fige pas ce mix pour la journée.
        if (!complete) return@withLock mine
        val common = if (remote.reached) share(day, mine) else null
        keep(common ?: mine, common != null)
    }

    /** Calcule un mix ; le booléen dit s'il est assez bon pour toute la journée. */
    private suspend fun compute(day: Long, before: Map<String, Long>): Pair<Mix, Boolean> {
        val seed = "mix:$day"
        val lib = library()
        val p = profile(lib)
        val seeds = p.seeds(6, seed)
        val artists = lib.artists.filter { usable(it.id) }.sortedBy { noise(seed, it.id) }.take(4).map { it.id }
        val recs = ArrayList<Track>()
        val near = coroutineScope {
            // Deux points de départ différents, renouvelés chaque jour.
            val calls = (0..1).map { k ->
                async { runCatching { api.recommendations(seeds.drop(k * 3).take(3).map { it.id }, artists.drop(k * 2).take(2)) }.getOrDefault(emptyList()) }
            }
            val n = async { nearArtists(artists.take(2), seed) }
            calls.forEach { recs += it.await() }
            n.await()
        }
        learn(p, recs + near, "today")
        val candidates = recs.map { Candidate(it, 0.5) } + near.map { Candidate(it, 0.35) } + p.known.values.map { Candidate(it, 0.0) }
        val tracks = compose(p, candidates, RecoConfig.MIX_SIZE, seed, SharedSettings.discoveryShare, proposed = before.mapValues { (day - it.value).toInt() })
        val mix = Mix(tracks, recs.isNotEmpty(), if (recs.isEmpty()) api.lastRecommendationError else null)
        return mix to (tracks.size >= 10 && (recs.isNotEmpty() || near.isNotEmpty()))
    }

    /** Appel au serveur pour les playlists de la semaine. Null : il ne répond pas ; vide : personne n'en a envoyé. */
    private suspend fun remoteWeek(method: String, week: Long, body: JSONObject? = null): List<Weekly>? = try {
        withTimeoutOrNull(5_000) { WeekStore.read(server.call(method, "/v1/week/$week", body)) }
    } catch (e: ServerException) {
        if (e.status == 404) emptyList() else null
    } catch (e: JSONException) {
        null
    }

    private suspend fun shareWeek(week: Long, list: List<Weekly>): List<Weekly>? =
        remoteWeek("PUT", week, WeekStore.write(week, list))?.ifEmpty { null }

    /** Playlists proposées, les mêmes toute la semaine et sur tous tes appareils ; de nouvelles chaque lundi. */
    suspend fun week(): List<Weekly> = weekLock.withLock {
        val week = monday()
        val saved = withContext(Dispatchers.IO) { weekStore.load() }
        suspend fun keep(list: List<Weekly>, shared: Boolean): List<Weekly> {
            withContext(Dispatchers.IO) { weekStore.save(WeekStore.Saved(week, list, shared)) }
            return list
        }
        val partial = saved?.takeIf { it.week == week && it.partial > 0 }
        // Sélection incomplète : gardée telle quelle une heure, pour que ses playlists s'ouvrent, puis recalculée.
        if (partial != null && System.currentTimeMillis() - partial.partial < 60 * 60_000) return@withLock partial.list
        if (saved != null && saved.week == week && partial == null) {
            if (!saved.shared) shareWeek(week, saved.list)?.let { return@withLock keep(it, true) }
            return@withLock saved.list
        }
        val remote = remoteWeek("GET", week)
        if (!remote.isNullOrEmpty()) return@withLock keep(remote, true)

        val before = saved?.takeIf { partial == null }?.list?.firstOrNull { it.id == "decouvertes" }?.tracks.orEmpty().mapTo(HashSet()) { it.id }
        val (mine, complete) = computeWeek(week, before)
        // SB'Music injoignable : on ne fige pas ces playlists pour la semaine.
        if (!complete) {
            val list = mine + partial?.list.orEmpty().filter { old -> mine.none { it.id == old.id } }
            if (list.isNotEmpty()) withContext(Dispatchers.IO) { weekStore.save(WeekStore.Saved(week, list, false, System.currentTimeMillis())) }
            return@withLock list
        }
        val common = if (remote != null) shareWeek(week, mine) else null
        keep(common ?: mine, common != null)
    }

    /** À la déconnexion : le compte suivant ne doit pas hériter de ces playlists. */
    fun forgetWeek() = weekStore.forget()

    private suspend fun computeWeek(week: Long, before: Set<String>): Pair<List<Weekly>, Boolean> {
        val seed = "week:$week"
        val lib = library()
        val p = profile(lib)
        suspend fun recs(tracks: List<Track>, artists: List<String> = emptyList()) =
            runCatching { api.recommendations(tracks.map { it.id }, artists) }.getOrDefault(emptyList())

        val recs = coroutineScope { p.seeds(6, seed).chunked(3).map { async { recs(it) } }.awaitAll().flatten() }
        // Un artiste à la fois : le reste de l'app garde des requêtes disponibles.
        val near = p.bestArtists(lib.artists.filter { usable(it.id) }).sortedBy { noise(seed, it.id) }.take(3).map { artist ->
            val me = artist.name.lowercase()
            val ids = listOf(artist.id).filter(::usable)
            // Sans identifiant, ses titres viennent de la recherche.
            val own = runCatching {
                if (ids.isNotEmpty()) api.artistTopTracks(artist.id) else api.search(artist.name, 30).tracks.filter { mainArtist(it) == me }
            }.getOrDefault(emptyList())
            val from = (p.known.values.filter { mainArtist(it) == me && !p.rejected(it) } + own).take(3)
            coroutineScope {
                val r = async { recs(from, ids) }
                val close = ids.firstOrNull()?.let { closeTracks(p, it, seed) }.orEmpty()
                Near(artist, own, close, r.await())
            }
        }
        learn(p, recs + near.flatMap { it.close + it.recs + it.own }, "any")
        val list = weekly(p, near, recs, lib.recent, before, seed, SharedSettings.discoveryShare)
        return list to (list.size >= 3 && list[0].id == "decouvertes" && (recs.isNotEmpty() || near.any { it.close.isNotEmpty() || it.recs.isNotEmpty() }))
    }

    /**
     * La suite d'une file qui se termine. [queue] : ce qui a été joué, le titre en cours en dernier.
     * [avoid] : artistes que tu viens de passer ; s'il y en a, on repart de tes goûts plutôt que de la file.
     */
    suspend fun next(queue: List<Track>, exclude: Set<String>, avoid: Set<String> = emptySet()): List<Track> {
        val seed = "radio:${System.currentTimeMillis()}"
        val lib = library()
        val p = profile(lib)
        val cuts = StyleCuts.now()
        val from = if (avoid.isEmpty()) queue.takeLast(3).reversed().filter { !p.rejected(it) && cuts.why(it.id) == null }.ifEmpty { p.seeds(3, seed) } else p.seeds(3, seed, avoid)
        val ids = from.mapNotNull { t -> t.artistId?.takeIf(::usable) ?: lib.artists.firstOrNull { ArtistNames.same(it.name, ArtistNames.split(t.artist).first()) }?.id?.takeIf(::usable) }.distinct()
        val (recs, near) = coroutineScope {
            val r = async { runCatching { api.recommendations(from.map { it.id }, ids.take(2)) }.getOrDefault(emptyList()) }
            val n = async { nearArtists(ids.take(1), seed) }
            r.await() to n.await()
        }
        learn(p, recs + near, "now")
        val close = from.map(::mainArtist).toSet() + near.map(::mainArtist)
        val candidates = recs.map { Candidate(it, 0.8) } + near.map { Candidate(it, 0.6) } +
            p.known.values.map { Candidate(it, if (mainArtist(it) in close) 0.8 else 0.0) }
        // Des styles coupés : on en choisit plus, pour qu'il en reste assez.
        val size = RecoConfig.RADIO_SIZE * if (cuts.isEmpty) 1 else 4
        val tracks = compose(p, candidates, size, seed, SharedSettings.discoveryShare, exclude = exclude, avoidArtists = avoid, previous = queue.lastOrNull()?.let(::mainArtist))
        if (cuts.isEmpty) return tracks
        StyleCuts.learn(server, tracks)
        return tracks.filter { cuts.why(it.id) == null }.take(RecoConfig.RADIO_SIZE)
    }
}

/** Le lundi de cette semaine (le 1er janvier 1970 était un jeudi). */
fun monday(): Long = LocalDate.now().toEpochDay().let { it - (it + 3) % 7 }
