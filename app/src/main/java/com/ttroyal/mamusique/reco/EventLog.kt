package com.ttroyal.mamusique.reco

import android.content.Context
import com.ttroyal.mamusique.api.Track
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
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

    /** Identifiant de cette installation, créé une fois. */
    lateinit var deviceId: String
        private set

    fun init(context: Context) {
        file = File(context.filesDir, "events.jsonl")
        val prefs = context.getSharedPreferences("device", Context.MODE_PRIVATE)
        deviceId = prefs.getString("id", null) ?: UUID.randomUUID().toString().also { prefs.edit().putString("id", it).apply() }
    }

    fun listen(l: Listen) = append("listen", l.at, l.track) {
        put("played", Math.round(l.played * 10) / 10.0)
        put("duration", Math.round(l.duration * 10) / 10.0)
        put("end", l.end.name.lowercase())
    }

    fun dislike(t: Track, on: Boolean) = append("dislike", System.currentTimeMillis(), t) { put("on", on) }

    private fun append(type: String, at: Long, t: Track, more: JSONObject.() -> Unit) {
        val line = JSONObject().apply {
            put("v", 1); put("uid", UUID.randomUUID().toString()); put("device", "android"); put("deviceId", deviceId)
            put("type", type); put("at", at); put("track", t.toJson())
            more()
        }.toString()
        io.execute { runCatching { file.appendText(line + "\n") } }
    }

    class Snapshot(val listens: List<Listen>, val dislikedTracks: List<Track>)

    /** Lit le journal (à appeler hors du thread principal). */
    fun read(): Snapshot = io.submit<Snapshot> {
        var lines = runCatching { file.readLines() }.getOrDefault(emptyList())
        if (lines.size > MAX) {
            lines = lines.takeLast(KEEP)
            runCatching {
                val tmp = File(file.path + ".tmp")
                tmp.writeText(lines.joinToString("\n", postfix = "\n"))
                tmp.renameTo(file)
            }
        }
        val listens = ArrayList<Listen>()
        val dislikes = LinkedHashMap<String, Track>()
        for (line in lines) runCatching {
            val o = JSONObject(line)
            val t = trackFrom(o.getJSONObject("track"))
            when (o.getString("type")) {
                "listen" -> listens += Listen(t, o.getLong("at"), o.getDouble("played"), o.getDouble("duration"), End.valueOf(o.getString("end").uppercase()))
                "dislike" -> if (o.getBoolean("on")) dislikes[t.id] = t else dislikes.remove(t.id)
            }
        }
        Snapshot(listens, dislikes.values.toList())
    }.get()
}

/** Mix du jour gardé jusqu'au lendemain, et titres proposés ces derniers jours. */
internal class MixStore(context: Context) {
    private val file = File(context.filesDir, "mix.json")

    class Saved(val day: Long, val fromApi: Boolean, val tracks: List<Track>, val proposed: Map<String, Long>)

    fun load(): Saved? = runCatching {
        val o = JSONObject(file.readText())
        val arr = o.getJSONArray("tracks")
        val p = o.getJSONObject("proposed")
        Saved(
            o.getLong("day"), o.getBoolean("fromApi"),
            (0 until arr.length()).map { trackFrom(arr.getJSONObject(it)) },
            p.keys().asSequence().associateWith { p.getLong(it) },
        )
    }.getOrNull()

    fun save(s: Saved) {
        runCatching {
            file.writeText(JSONObject().apply {
                put("day", s.day); put("fromApi", s.fromApi)
                put("tracks", JSONArray().apply { s.tracks.forEach { put(it.toJson()) } })
                put("proposed", JSONObject(s.proposed))
            }.toString())
        }
    }
}
