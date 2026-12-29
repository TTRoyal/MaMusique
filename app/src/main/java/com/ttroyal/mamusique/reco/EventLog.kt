package com.ttroyal.mamusique.reco

import android.content.Context
import android.content.SharedPreferences
import com.ttroyal.mamusique.BuildConfig
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.ArtistNames
import com.ttroyal.mamusique.api.Dislikes
import com.ttroyal.mamusique.api.HiddenPlaylists
import com.ttroyal.mamusique.api.LocalFollows
import com.ttroyal.mamusique.api.RecentSearches
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.onair.OnAir
import com.ttroyal.mamusique.onair.Progress
import com.ttroyal.mamusique.onair.Show
import com.ttroyal.mamusique.onair.Station
import com.ttroyal.mamusique.player.PlayHistory
import com.ttroyal.mamusique.playlists.PlaylistStyles
import com.ttroyal.mamusique.ui.components.refreshPlaylists
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.util.TimeZone
import java.util.UUID
import java.util.concurrent.Executors

internal fun Track.toJson() = JSONObject().apply {
    put("id", id); put("title", title); put("artist", artist)
    artistId?.let { put("artistId", it) }
    album?.let { put("album", it) }
    albumId?.let { put("albumId", it) }
    duration?.let { put("duration", it) }
    thumbnail?.let { put("thumbnail", it) }
    url?.let { put("url", it) }
}

internal fun trackFrom(o: JSONObject) = Track(
    id = o.getString("id"),
    title = o.optString("title"),
    artist = o.optString("artist"),
    artistId = o.optString("artistId").ifEmpty { null },
    album = o.optString("album").ifEmpty { null },
    albumId = o.optString("albumId").ifEmpty { null },
    duration = if (o.has("duration")) o.getDouble("duration") else null,
    thumbnail = o.optString("thumbnail").ifEmpty { null },
    url = if (o.isNull("url")) null else o.optString("url").ifEmpty { null },
)

/**
 * Journal des écoutes et des « Je n'aime pas » : un objet JSON par ligne, même format que sur PC
 * (pc/src/reco/log.rs). Chaque ligne a un `uid` unique et ne change plus : deux journaux se
 * fusionnent en gardant une ligne par `uid`.
 *
 *     {"v":1,"uid":"…","device":"android","deviceId":"…","type":"listen","at":<ms>,"track":{…},"played":<s>,"duration":<s>,"end":"done|skip|stop"}
 *       et les circonstances de l'écoute (« Une écoute » dans server/README.md)
 *     {"v":1,"uid":"…","device":"android","deviceId":"…","type":"dislike","at":<ms>,"track":{…},"on":true}
 *     {…,"type":"like","at":<ms>,"track":{…},"on":true}  (titre liké ou plus ; le compte SB'Music fait foi, ceci garde la date)
 *     {…,"type":"hide","at":<ms>,"playlist":{"id":"…"},"on":true}
 *     {…,"type":"follow","at":<ms>,"artist":{"name":"…","image":"…"},"on":true}
 *     {…,"type":"playlist","at":<ms>,"playlist":{"id":"…"},"settings":{…}}  (tous les réglages, voir PlaylistStyle)
 *     {…,"type":"onair","at":<ms>,"track":{…},"played":<s>}  (temps de radio ou de podcast, pour le bilan seulement)
 *     {…,"type":"station","at":<ms>,"station":{"id","name","url","image","about"},"on":true}
 *     {…,"type":"setting","at":<ms>,"setting":{"id":"transition"},"value":"dj"}  (réglages communs, voir SharedSettings)
 *     {…,"type":"search","at":<ms>,"search":{"id":"artist:…","kind":"artist|album|track|playlist","title","by","image","track":{…}},"on":true}  (résultat de recherche ouvert, voir RecentSearches)
 *     {…,"type":"show","at":<ms>,"show":{"id","name","author","image"},"on":true}
 *     {…,"type":"episode","at":<ms>,"track":{…},"position":<s>,"duration":<s>}  (où tu en es dans un épisode de podcast)
 */
object EventLog {
    private const val MAX = 4000
    private const val KEEP = 3000
    private val io = Executors.newSingleThreadExecutor()
    private lateinit var file: File
    private lateinit var outbox: File
    private lateinit var prefs: SharedPreferences

    /** Appelé quand il y a du nouveau à envoyer. */
    @Volatile var onNew: (() -> Unit)? = null

    /** Identifiant de cette installation, créé une fois. */
    lateinit var deviceId: String
        private set

    fun init(context: Context) {
        file = File(context.filesDir, "events.jsonl")
        outbox = File(context.filesDir, "outbox.jsonl")
        prefs = context.getSharedPreferences("device", Context.MODE_PRIVATE)
        deviceId = prefs.getString("id", null) ?: UUID.randomUUID().toString().also { prefs.edit().putString("id", it).apply() }
    }

    /** Du temps passé sur une radio ou un épisode de podcast : pour le bilan seulement, jamais une écoute. */
    fun air(t: Track, played: Double) = append(json("onair", System.currentTimeMillis()) {
        put("track", t.toJson())
        put("played", Math.round(played * 10) / 10.0)
        put("tz", zone()); put("app", BuildConfig.VERSION_CODE)
    })

    /** Décalage avec l'heure universelle, en minutes : l'heure qu'il était là où tu étais. */
    private fun zone() = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000

    /** Titre liké, ou plus : SB'Music garde les likes mais pas leur date. */
    fun like(t: Track, on: Boolean) = append(json("like", System.currentTimeMillis()) { put("track", t.toJson()); put("on", on) })

    /** [how] : les circonstances de l'écoute, voir SmartQueue. */
    fun listen(l: Listen, how: JSONObject) = append(json("listen", l.at) {
        put("track", l.track.toJson())
        put("played", Math.round(l.played * 10) / 10.0)
        put("duration", Math.round(l.duration * 10) / 10.0)
        put("end", l.end.name.lowercase())
        if (l.car) put("car", true)
        l.playlist?.let { put("playlist", JSONObject().put("id", it)) }
        how.keys().forEach { put(it, how.get(it)) }
        put("tz", zone()); put("app", BuildConfig.VERSION_CODE)
    })

    fun dislike(t: Track, on: Boolean) = append(dislikeJson(t, on, System.currentTimeMillis()))

    /** Playlist masquée parce que SB'Music ne permet pas de la supprimer. */
    fun hide(playlistId: String) = append(hideJson(playlistId, System.currentTimeMillis()))

    /** Artiste suivi (ou plus suivi) par son nom, faute d'identifiant SB'Music. */
    fun follow(a: Artist, on: Boolean) = append(followJson(a, on, System.currentTimeMillis()))

    /** Réglages d'une playlist (cover, couleur, transition…), tous à chaque fois. */
    fun playlist(id: String, settings: JSONObject, at: Long) = append(json("playlist", at) {
        put("playlist", JSONObject().put("id", id)); put("settings", settings)
    })

    /** Réglage commun à tous les appareils (voir SharedSettings). */
    fun setting(id: String, value: Any) = append(settingJson(id, value, System.currentTimeMillis()))

    /** Radio gardée ou podcast suivi, ou plus : [type] « station » ou « show ». */
    fun onAir(type: String, what: JSONObject, on: Boolean) = append(json(type, System.currentTimeMillis()) { put(type, what); put("on", on) })

    /** Résultat de recherche ouvert ([on]), ou retiré des recherches récentes. Rend l'événement noté. */
    fun search(what: JSONObject, on: Boolean): JSONObject = json("search", System.currentTimeMillis()) { put("search", what); put("on", on) }.also(::append)

    /** Dernières recherches connues du journal (hors du thread principal). */
    fun searches(): List<JSONObject> = io.submit<List<JSONObject>> { choices(lines(file)).filterKeys { it.type == "search" }.values.toList() }.get()

    /** Où tu en es dans un épisode de podcast. */
    fun episode(p: Progress) = append(json("episode", p.at) {
        put("track", p.track.toJson())
        put("position", Math.round(p.position * 10) / 10.0)
        put("duration", Math.round(p.duration * 10) / 10.0)
    })

    /** Dernières positions connues du journal (hors du thread principal). */
    fun episodes(): List<JSONObject> = io.submit<List<JSONObject>> { choices(lines(file)).filterKeys { it.type == "episode" }.values.toList() }.get()

    /** Radios et podcasts connus du journal (hors du thread principal). */
    fun onAirChoices(): List<JSONObject> = io.submit<List<JSONObject>> {
        choices(lines(file)).filterKeys { it.type == "station" || it.type == "show" }.values.sortedBy { it.optLong("at") }
    }.get()

    /** Derniers réglages de playlist connus du journal (hors du thread principal). */
    fun playlists(): List<JSONObject> = io.submit<List<JSONObject>> { choices(lines(file)).filterKeys { it.type == "playlist" }.values.toList() }.get()

    private fun dislikeJson(t: Track, on: Boolean, at: Long) = json("dislike", at) { put("track", t.toJson()); put("on", on) }
    private fun settingJson(id: String, value: Any, at: Long) = json("setting", at) { put("setting", JSONObject().put("id", id)); put("value", value) }
    private fun hideJson(id: String, at: Long) = json("hide", at) { put("playlist", JSONObject().put("id", id)); put("on", true) }
    private fun followJson(a: Artist, on: Boolean, at: Long) = json("follow", at) {
        put("artist", JSONObject().put("name", a.name).apply { a.image?.let { put("image", it) } })
        put("on", on)
    }

    private fun json(type: String, at: Long, more: JSONObject.() -> Unit) = JSONObject().apply {
        put("v", 1); put("uid", UUID.randomUUID().toString()); put("device", "android"); put("deviceId", deviceId)
        put("type", type); put("at", at)
        more()
    }

    private fun lines(f: File) = runCatching { f.readLines() }.getOrDefault(emptyList()).filter { it.isNotBlank() }
    private fun parse(line: String) = runCatching { JSONObject(line) }.getOrNull()
    private fun add(f: File, lines: List<String>) { if (lines.isNotEmpty()) f.appendText(lines.joinToString("\n", postfix = "\n")) }
    private fun replace(f: File, lines: List<String>) {
        val tmp = File(f.path + ".tmp")
        tmp.writeText(lines.joinToString("") { it + "\n" })
        if (!tmp.renameTo(f)) throw IOException("écriture impossible : $f")
    }

    /**
     * Premier lancement avec la synchro : tout ce qui est déjà noté est à envoyer, ainsi que les
     * « Je n'aime pas » d'avant le journal (sans date : `at` vaut 1, un choix plus récent gagne).
     */
    private fun prepareOutbox() {
        if (outbox.exists()) return shareLists()
        val all = lines(file)
        val s = snapshot(all)
        val old = Dislikes.ids.value.filter { id -> s.dislikedTracks.none { it.id == id } }.map { id ->
            val t = s.listens.firstOrNull { it.track.id == id }?.track ?: Track(id, "", "")
            dislikeJson(t, true, 1).toString()
        }
        add(file, old)
        replace(outbox, all + old)
        shareLists()
    }

    /**
     * Une seule fois : réunit les playlists masquées et les artistes suivis d'avant leur partage.
     * Ceux d'ici partent avec `at` à 1 (date inconnue), et ceux que l'autre appareil a envoyés
     * quand cette app ne les comprenait pas encore sont repris du journal.
     */
    private fun shareLists() {
        shareSettings()
        if (prefs.getBoolean("listsShared", false)) return
        val known = choices(lines(file)).filterKeys { it.type == "hide" || it.type == "follow" }
        val old = (HiddenPlaylists.ids().map { hideJson(it, 1) } + LocalFollows.all().map { followJson(it, true, 1) })
            .filter { choice(it) !in known }.map { it.toString() }
        apply(known.values)
        // D'abord ce qui part : une coupure entre les deux ferait au pire un envoi en double.
        add(outbox, old)
        add(file, old)
        prefs.edit().putBoolean("listsShared", true).apply()
    }

    /** Une seule fois, comme [shareLists] : réunit les réglages d'avant leur partage. */
    private fun shareSettings() {
        // À renommer quand SharedSettings grandit, pour réunir aussi les nouveaux réglages.
        if (prefs.getBoolean("settingsShared9", false)) return
        val known = choices(lines(file)).filterKeys { it.type == "setting" }
        val old = SharedSettings.chosen().filterKeys { Choice("setting", it) !in known }.map { (id, v) -> settingJson(id, v, 1).toString() }
        apply(known.values)
        add(outbox, old)
        add(file, old)
        prefs.edit().putBoolean("settingsShared9", true).apply()
    }

    /** Ajoute au journal et à ce qui reste à envoyer au serveur. */
    private fun append(event: JSONObject) {
        val line = listOf(event.toString())
        io.execute {
            runCatching { prepareOutbox(); add(file, line); add(outbox, line) }
            onNew?.invoke()
        }
    }

    /** Les plus anciens événements pas encore envoyés (hors du thread principal). */
    fun pending(max: Int): List<String> = io.submit<List<String>> { prepareOutbox(); lines(outbox).take(max) }.get()

    /**
     * Les [sent] premiers événements en attente sont arrivés au serveur ; [received] vient de lui.
     * Rend les choix qui ont pu changer, dans leur état actuel, pour [apply].
     */
    fun commit(sent: Int, received: List<JSONObject>): List<JSONObject> = io.submit<List<JSONObject>> {
        val all = lines(file)
        val known = all.mapNotNullTo(HashSet()) { parse(it)?.optString("uid") }
        val fresh = received.filter { it.optString("uid").isNotEmpty() && known.add(it.optString("uid")) }
        val new = fresh.map { it.toString() }
        add(file, new)
        if (fresh.any { it.optString("type") == "listen" }) PlayHistory.changed()
        val latest = choices(all + new)
        if (sent > 0) replace(outbox, lines(outbox).drop(sent))
        fresh.mapNotNull(::choice).distinct().mapNotNull { latest[it] }
    }.get()

    class Snapshot(val listens: List<Listen>, val dislikedTracks: List<Track>)

    /** Un choix que chaque appareil peut faire et défaire : le plus récent gagne. */
    private data class Choice(val type: String, val target: String)

    private fun choice(o: JSONObject): Choice? {
        val type = o.optString("type")
        val target = when (type) {
            "dislike", "episode" -> o.optJSONObject("track")?.optString("id")
            "hide", "playlist" -> o.optJSONObject("playlist")?.optString("id")
            "follow" -> o.optJSONObject("artist")?.optString("name")?.let { ArtistNames.clean(it).lowercase() }
            "station", "show", "setting", "search" -> o.optJSONObject(type)?.optString("id")
            else -> null
        }
        return if (target.isNullOrEmpty()) null else Choice(type, target)
    }

    /**
     * Pour chaque choix, son événement le plus récent. À la même date (`at` à 1 : date inconnue), le
     * plus grand `uid` gagne, pour que tous les appareils gardent le même.
     */
    private fun choices(lines: List<String>): Map<Choice, JSONObject> {
        val m = LinkedHashMap<Choice, JSONObject>()
        for (o in lines.mapNotNull(::parse)) {
            val c = choice(o) ?: continue
            val old = m[c]
            if (old == null || compareValuesBy(old, o, { it.optLong("at") }, { it.optString("uid") }) <= 0) m[c] = o
        }
        return m
    }

    /** Applique dans l'app des choix venus du journal. */
    fun apply(choices: Collection<JSONObject>) {
        val (dislikes, lists) = choices.partition { it.optString("type") == "dislike" }
        Dislikes.receive(dislikes.associate { it.getJSONObject("track").getString("id") to it.optBoolean("on") })
        RecentSearches.receive(lists.filter { it.optString("type") == "search" })
        for (o in lists) when (o.optString("type")) {
            "playlist" -> PlaylistStyles.receive(o)
            "setting" -> SharedSettings.receive(o.getJSONObject("setting").getString("id"), o.opt("value"))
            "station" -> Station.from(o.getJSONObject("station"))?.let { OnAir.receive(it, o.optBoolean("on")) }
            "show" -> Show.from(o.getJSONObject("show"))?.let { OnAir.receive(it, o.optBoolean("on")) }
            "episode" -> runCatching { Progress(trackFrom(o.getJSONObject("track")), o.getDouble("position"), o.optDouble("duration", 0.0), o.getLong("at")) }.onSuccess { OnAir.receive(it) }
            "hide" -> HiddenPlaylists.receive(o.getJSONObject("playlist").getString("id"), o.optBoolean("on"))
            "follow" -> {
                val a = o.getJSONObject("artist")
                val name = ArtistNames.clean(a.getString("name"))
                LocalFollows.receive(Artist(ArtistNames.id(name), name, a.optString("image").ifEmpty { null }), o.optBoolean("on"))
            }
        }
        if (lists.any { it.optString("type") in setOf("hide", "follow") }) refreshPlaylists()
    }

    private fun snapshot(lines: List<String>): Snapshot {
        val listens = lines.mapNotNull(::parse).filter { it.optString("type") == "listen" }.mapNotNull { o ->
            runCatching {
                Listen(trackFrom(o.getJSONObject("track")), o.getLong("at"), o.getDouble("played"), o.getDouble("duration"), End.valueOf(o.getString("end").uppercase()), playlist = o.optJSONObject("playlist")?.optString("id")?.ifEmpty { null })
            }.getOrNull()
        }
        val disliked = choices(lines).filter { (c, o) -> c.type == "dislike" && o.optBoolean("on") }.values
        return Snapshot(listens, disliked.map { trackFrom(it.getJSONObject("track")) })
    }

    /** Lit le journal (à appeler hors du thread principal). */
    fun read(): Snapshot = io.submit<Snapshot> {
        var all = lines(file)
        if (all.size > MAX) {
            // On garde tous les « Je n'aime pas » et les écoutes les plus récentes (l'autre appareil
            // peut en envoyer d'anciennes : l'ordre des lignes ne suffit pas).
            fun at(line: String) = parse(line)?.takeIf { it.optString("type") == "listen" }?.optLong("at")
            val from = all.mapNotNull(::at).sorted().takeLast(KEEP).firstOrNull() ?: 0L
            // Les positions d'épisode et les recherches remplacées par une plus récente ne servent plus.
            val latest = choices(all).filterKeys { it.type == "episode" || it.type == "search" }.values.mapTo(HashSet()) { it.optString("uid") }
            all = all.filter { l ->
                val o = parse(l)
                if (o?.optString("type") in setOf("episode", "search")) o!!.optString("uid") in latest else at(l).let { it == null || it >= from }
            }
            runCatching { replace(file, all) }
        }
        snapshot(all)
    }.get()
}

/** Mix du jour gardé jusqu'au lendemain, et titres proposés ces derniers jours. */
internal class MixStore(context: Context) {
    private val file = File(context.filesDir, "mix.json")

    /** [shared] : c'est le mix enregistré sur le serveur, le même sur tous tes appareils. */
    class Saved(val day: Long, val fromApi: Boolean, val tracks: List<Track>, val proposed: Map<String, Long>, val shared: Boolean)

    fun load(): Saved? = runCatching {
        val o = JSONObject(file.readText())
        val arr = o.getJSONArray("tracks")
        val p = o.getJSONObject("proposed")
        Saved(
            o.getLong("day"), o.getBoolean("fromApi"),
            (0 until arr.length()).map { trackFrom(arr.getJSONObject(it)) },
            p.keys().asSequence().associateWith { p.getLong(it) },
            o.optBoolean("shared"),
        )
    }.getOrNull()

    fun save(s: Saved) {
        runCatching {
            file.writeText(JSONObject().apply {
                put("day", s.day); put("fromApi", s.fromApi); put("shared", s.shared)
                put("tracks", JSONArray().apply { s.tracks.forEach { put(it.toJson()) } })
                put("proposed", JSONObject(s.proposed))
            }.toString())
        }
    }
}

/** Playlists de la semaine, gardées jusqu'au lundi suivant. */
internal class WeekStore(context: Context) {
    private val file = File(context.filesDir, "week.json")

    /** [week] : le lundi où elle commence ; [shared] : ce sont celles du serveur ; [partial] : heure du calcul d'une sélection incomplète, sinon 0. */
    class Saved(val week: Long, val list: List<Weekly>, val shared: Boolean, val partial: Long = 0)

    fun load(): Saved? = runCatching {
        val o = JSONObject(file.readText())
        Saved(o.getLong("week"), read(o), o.optBoolean("shared"), o.optLong("partial"))
    }.getOrNull()

    fun save(s: Saved) {
        runCatching { file.writeText(write(s.week, s.list).put("shared", s.shared).put("partial", s.partial).toString()) }
    }

    fun forget() { file.delete() }

    /** Même format dans le fichier et sur le serveur (`/v1/week/{lundi}`). */
    companion object {
        fun write(week: Long, list: List<Weekly>): JSONObject = JSONObject().put("week", week).put("playlists", JSONArray(list.map { w ->
            JSONObject().put("id", w.id).put("name", w.name).put("about", w.about).put("image", w.image ?: JSONObject.NULL)
                .put("tracks", JSONArray(w.tracks.map { it.toJson() }))
        }))

        fun read(o: JSONObject): List<Weekly> {
            val a = o.getJSONArray("playlists")
            return (0 until a.length()).map(a::getJSONObject).map { w ->
                val t = w.getJSONArray("tracks")
                Weekly(
                    w.getString("id"), w.getString("name"), w.optString("about"), if (w.isNull("image")) null else w.getString("image"),
                    (0 until t.length()).map { trackFrom(t.getJSONObject(it)) },
                )
            }.filter { it.tracks.isNotEmpty() }
        }
    }
}
