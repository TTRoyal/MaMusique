package com.ttroyal.mamusique.reco

import android.content.Context
import com.ttroyal.mamusique.api.Dislikes
import com.ttroyal.mamusique.api.Track
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.util.UUID
import java.util.concurrent.Executors

internal fun Track.toJson() = JSONObject().apply {
    put("id", id); put("title", title); put("artist", artist)
    artistId?.let { put("artistId", it) }
    album?.let { put("album", it) }
    albumId?.let { put("albumId", it) }
    duration?.let { put("duration", it) }
    thumbnail?.let { put("thumbnail", it) }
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
)

/**
 * Journal des écoutes et des « Je n'aime pas » : un objet JSON par ligne, même format que sur PC
 * (pc/src/reco/log.rs). Chaque ligne a un `uid` unique et ne change plus : deux journaux se
 * fusionnent en gardant une ligne par `uid`.
 *
 *     {"v":1,"uid":"…","device":"android","deviceId":"…","type":"listen","at":<ms>,"track":{…},"played":<s>,"duration":<s>,"end":"done|skip|stop"}
 *     {"v":1,"uid":"…","device":"android","deviceId":"…","type":"dislike","at":<ms>,"track":{…},"on":true}
 */
object EventLog {
    private const val MAX = 4000
    private const val KEEP = 3000
    private val io = Executors.newSingleThreadExecutor()
    private lateinit var file: File
    private lateinit var outbox: File

    /** Appelé quand il y a du nouveau à envoyer. */
    @Volatile var onNew: (() -> Unit)? = null

    /** Identifiant de cette installation, créé une fois. */
    lateinit var deviceId: String
        private set

    fun init(context: Context) {
        file = File(context.filesDir, "events.jsonl")
        outbox = File(context.filesDir, "outbox.jsonl")
        val prefs = context.getSharedPreferences("device", Context.MODE_PRIVATE)
        deviceId = prefs.getString("id", null) ?: UUID.randomUUID().toString().also { prefs.edit().putString("id", it).apply() }
    }

    fun listen(l: Listen) = append("listen", l.at, l.track) {
        put("played", Math.round(l.played * 10) / 10.0)
        put("duration", Math.round(l.duration * 10) / 10.0)
        put("end", l.end.name.lowercase())
    }

    fun dislike(t: Track, on: Boolean) = append("dislike", System.currentTimeMillis(), t) { put("on", on) }

    private fun json(type: String, at: Long, t: Track, more: JSONObject.() -> Unit) = JSONObject().apply {
        put("v", 1); put("uid", UUID.randomUUID().toString()); put("device", "android"); put("deviceId", deviceId)
        put("type", type); put("at", at); put("track", t.toJson())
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
        if (outbox.exists()) return
        val all = lines(file)
        val s = snapshot(all)
        val old = Dislikes.ids.value.filter { id -> s.dislikedTracks.none { it.id == id } }.map { id ->
            val t = s.listens.firstOrNull { it.track.id == id }?.track ?: Track(id, "", "")
            json("dislike", 1, t) { put("on", true) }.toString()
        }
        add(file, old)
        replace(outbox, all + old)
    }

    /** Ajoute au journal et à ce qui reste à envoyer au serveur. */
    private fun append(type: String, at: Long, t: Track, more: JSONObject.() -> Unit) {
        val line = listOf(json(type, at, t, more).toString())
        io.execute {
            runCatching { prepareOutbox(); add(file, line); add(outbox, line) }
            onNew?.invoke()
        }
    }

    /** Les plus anciens événements pas encore envoyés (hors du thread principal). */
    fun pending(max: Int): List<String> = io.submit<List<String>> { prepareOutbox(); lines(outbox).take(max) }.get()

    /**
     * Les [sent] premiers événements en attente sont arrivés au serveur ; [received] vient de lui.
     * Rend les titres dont le « Je n'aime pas » a pu changer, avec leur état actuel.
     */
    fun commit(sent: Int, received: List<JSONObject>): Map<String, Boolean> = io.submit<Map<String, Boolean>> {
        val all = lines(file)
        val known = all.mapNotNullTo(HashSet()) { parse(it)?.optString("uid") }
        val fresh = received.filter { it.optString("uid").isNotEmpty() && known.add(it.optString("uid")) }
        val new = fresh.map { it.toString() }
        add(file, new)
        val states = dislikeStates(all + new)
        if (sent > 0) replace(outbox, lines(outbox).drop(sent))
        fresh.filter { it.optString("type") == "dislike" }.mapNotNull { o ->
            val id = o.optJSONObject("track")?.optString("id")
            states[id]?.let { it.track.id to it.on }
        }.toMap()
    }.get()

    class Snapshot(val listens: List<Listen>, val dislikedTracks: List<Track>)
    private class Dislike(val at: Long, val on: Boolean, val track: Track)

    /** Pour chaque titre, le « Je n'aime pas » le plus récent. */
    private fun dislikeStates(lines: List<String>): Map<String, Dislike> {
        val m = LinkedHashMap<String, Dislike>()
        for (o in lines.mapNotNull(::parse)) if (o.optString("type") == "dislike") runCatching {
            val d = Dislike(o.getLong("at"), o.getBoolean("on"), trackFrom(o.getJSONObject("track")))
            if ((m[d.track.id]?.at ?: Long.MIN_VALUE) <= d.at) m[d.track.id] = d
        }
        return m
    }

    private fun snapshot(lines: List<String>): Snapshot {
        val listens = lines.mapNotNull(::parse).filter { it.optString("type") == "listen" }.mapNotNull { o ->
            runCatching {
                Listen(trackFrom(o.getJSONObject("track")), o.getLong("at"), o.getDouble("played"), o.getDouble("duration"), End.valueOf(o.getString("end").uppercase()))
            }.getOrNull()
        }
        return Snapshot(listens, dislikeStates(lines).values.filter { it.on }.map { it.track })
    }

    /** Lit le journal (à appeler hors du thread principal). */
    fun read(): Snapshot = io.submit<Snapshot> {
        var all = lines(file)
        if (all.size > MAX) {
            // On garde tous les « Je n'aime pas » et les écoutes les plus récentes (l'autre appareil
            // peut en envoyer d'anciennes : l'ordre des lignes ne suffit pas).
            fun at(line: String) = parse(line)?.takeIf { it.optString("type") == "listen" }?.optLong("at")
            val from = all.mapNotNull(::at).sorted().takeLast(KEEP).firstOrNull() ?: 0L
            all = all.filter { l -> at(l).let { it == null || it >= from } }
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
