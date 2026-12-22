package com.ttroyal.mamusique.playlists

import android.content.Context
import android.net.Uri
import android.util.Log
import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.server.MaServer
import com.ttroyal.mamusique.server.ServerException
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors

/** DEFAULT : la cover de SB'Music, sinon celle du premier titre. Aussi ce qu'une version plus récente ajouterait. */
enum class CoverKind { DEFAULT, DRAWN, PHOTO, MOSAIC, FIRST }

/** APP : le réglage général de l'app. */
enum class Transition { APP, DJ, FADE, OFF }

/**
 * Réglages d'une playlist. Même format que pc/src/playlists.rs : ils passent d'un appareil à
 * l'autre par le journal (événement `playlist`), la photo par /v1/playlists/{id}/cover.
 */
data class PlaylistStyle(
    val description: String = "",
    val kind: CoverKind = CoverKind.DEFAULT,
    val motif: String = "vagues",
    val icon: String = "note",
    /** Version de la photo : heure de son choix, en ms. */
    val photo: Long? = null,
    /** « #RRGGBB », ou rien : tirée de la cover. */
    val color: String? = null,
    val tintPlayer: Boolean = false,
    val transition: Transition = Transition.APP,
    val transitionSecs: Int = 8,
    val shuffle: Boolean = false,
    val goOn: Boolean = true,
    /** Réglages reçus tels quels : les champs d'une version plus récente ne sont pas perdus. */
    private val raw: String = "{}",
) {
    /** Couleur choisie ; une cover dessinée en a toujours une. */
    val ownColor: Int? get() = color?.let(PlaylistColors::parse) ?: PlaylistColors.ALL[0].second.takeIf { kind == CoverKind.DRAWN }

    /**
     * Adresse de la cover (adresses `drawn:`, `cover:` et `mosaic:` comprises, voir [PlaylistCovers]).
     * [image] : celle de SB'Music ; [thumbs] : pochettes différentes des premiers titres.
     */
    fun coverUrl(id: String, image: String?, thumbs: List<String>): String? {
        val usual = image ?: thumbs.firstOrNull()
        return when (kind) {
            CoverKind.DEFAULT -> usual
            CoverKind.FIRST -> thumbs.firstOrNull() ?: usual
            CoverKind.MOSAIC -> if (thumbs.size >= 4) "mosaic:" + thumbs.take(4).joinToString("\n") else usual
            CoverKind.PHOTO -> photo?.let { "cover:$it:$id" } ?: usual
            CoverKind.DRAWN -> "drawn:$motif:$icon:${PlaylistColors.hex(ownColor!!)}"
        }
    }

    fun toJson(): JSONObject = JSONObject(raw).apply {
        put("description", description)
        put("cover", (optJSONObject("cover") ?: JSONObject()).apply {
            put("kind", kind.name.lowercase())
            put("motif", motif)
            put("icon", icon)
            put("photo", photo ?: JSONObject.NULL)
        })
        put("color", color ?: JSONObject.NULL)
        put("tint_player", tintPlayer)
        put("transition", transition.name.lowercase())
        put("transition_secs", transitionSecs)
        put("shuffle", shuffle)
        put("continue", goOn)
    }

    companion object {
        fun parse(o: JSONObject): PlaylistStyle {
            val c = o.optJSONObject("cover") ?: JSONObject()
            // optString rend « null » pour un null JSON.
            fun JSONObject.text(k: String) = if (isNull(k)) null else optString(k)
            val base = PlaylistStyle()
            return PlaylistStyle(
                description = o.text("description").orEmpty(),
                kind = CoverKind.entries.firstOrNull { it.name.lowercase() == c.text("kind") } ?: base.kind,
                motif = c.text("motif") ?: base.motif,
                icon = c.text("icon") ?: base.icon,
                photo = if (c.isNull("photo")) null else c.optLong("photo"),
                color = o.text("color"),
                tintPlayer = o.optBoolean("tint_player", base.tintPlayer),
                transition = Transition.entries.firstOrNull { it.name.lowercase() == o.text("transition") } ?: base.transition,
                transitionSecs = o.optDouble("transition_secs", 8.0).toInt().coerceIn(2, 20),
                shuffle = o.optBoolean("shuffle", base.shuffle),
                goOn = o.optBoolean("continue", base.goOn),
                raw = o.toString(),
            )
        }
    }
}

/** Les réglages gardés sur ce téléphone, et leurs photos. */
object PlaylistStyles {
    /** [waiting] : photo pas encore arrivée sur le serveur ; l'événement partira après elle. */
    private class Saved(val at: Long, val style: PlaylistStyle, val waiting: Boolean)

    private const val TAG = "PlaylistStyles"
    private val disk = Executors.newSingleThreadExecutor()
    private lateinit var file: File
    private lateinit var photos: File
    private var saved: Map<String, Saved> = emptyMap()

    private val _all = MutableStateFlow<Map<String, PlaylistStyle>>(emptyMap())
    val all: StateFlow<Map<String, PlaylistStyle>> = _all.asStateFlow()

    /** À appeler après EventLog.init et avant la synchro. */
    fun init(context: Context) {
        file = File(context.filesDir, "playlists.json")
        photos = File(context.filesDir, "covers").apply { mkdirs() }
        if (!file.exists()) {
            // Première version qui connaît ces réglages : reprend ceux que l'autre appareil a déjà envoyés.
            disk.execute { runCatching { EventLog.playlists().forEach(::receive) }; synchronized(this) { change(saved) } }
            return
        }
        runCatching {
            val o = JSONObject(file.readText())
            change(o.keys().asSequence().associateWith { k ->
                val s = o.getJSONObject(k)
                Saved(s.getLong("at"), PlaylistStyle.parse(s.getJSONObject("settings")), s.optBoolean("waiting"))
            }, write = false)
        }.onFailure { Log.w(TAG, "réglages illisibles", it) }
    }

    fun get(id: String?): PlaylistStyle? = _all.value[id]

    private fun change(next: Map<String, Saved>, write: Boolean = true) {
        saved = next
        _all.value = next.mapValues { it.value.style }
        if (write) disk.execute {
            val text = JSONObject().apply {
                next.forEach { (id, s) -> put(id, JSONObject().put("at", s.at).put("settings", s.style.toJson()).put("waiting", s.waiting)) }
            }.toString()
            val tmp = File(file.path + ".tmp")
            runCatching { tmp.writeText(text); tmp.renameTo(file) }.onFailure { Log.w(TAG, "réglages non enregistrés", it) }
        }
    }

    /** Enregistre les réglages. [newPhoto] : une image rangée par [keepPhoto] reste à envoyer. */
    fun save(id: String, style: PlaylistStyle, newPhoto: Boolean) {
        val at = System.currentTimeMillis()
        val waiting = synchronized(this) {
            val old = saved[id]
            if (newPhoto) dropPhoto(id, old?.style?.photo)
            // Une photo déjà en attente le reste.
            (newPhoto || old?.waiting == true).also { change(saved + (id to Saved(at, style, it))) }
        }
        if (waiting) EventLog.onNew?.invoke() else EventLog.playlist(id, style.toJson(), at)
    }

    /** Réglages venus du journal (événement `playlist`). */
    fun receive(event: JSONObject) {
        val id = event.optJSONObject("playlist")?.optString("id")?.ifEmpty { null } ?: return
        val style = PlaylistStyle.parse(event.optJSONObject("settings") ?: return)
        val at = event.optLong("at")
        synchronized(this) {
            if ((saved[id]?.at ?: Long.MIN_VALUE) <= at) change(saved + (id to Saved(at, style, false)))
        }
    }

    /** Envoie les photos en attente, puis les réglages qui vont avec. */
    suspend fun pushPhotos(server: MaServer) {
        for ((id, s) in synchronized(this) { saved.filterValues { it.waiting } }) {
            val jpeg = s.style.photo?.let { v -> runCatching { photoFile(id, v).readBytes() }.getOrNull() }
            if (jpeg != null) try {
                server.cover("PUT", id, jpeg)
            } catch (e: ServerException) {
                Log.w(TAG, "photo pas encore envoyée (${e.status})")
                continue
            }
            // Changés pendant l'envoi : ils partiront au prochain passage.
            val still = synchronized(this) {
                (saved[id]?.at == s.at).also { if (it) change(saved + (id to Saved(s.at, s.style, false))) }
            }
            if (still) EventLog.playlist(id, s.style.toJson(), s.at)
        }
    }

    /** Playlist supprimée : sa photo ne sert plus à aucun appareil. */
    fun forget(id: String, server: MaServer) {
        if (get(id)?.photo != null) MainScope().launch { runCatching { server.cover("DELETE", id) } }
    }

    /* ---------- Photos ---------- */

    private fun photoFile(id: String, version: Long) = File(photos, id.replace(Regex("[^A-Za-z0-9-]"), "_") + "-$version.jpg")

    /** Range une photo préparée et rend sa version. */
    fun keepPhoto(id: String, jpeg: ByteArray): Long {
        val v = System.currentTimeMillis()
        photoFile(id, v).writeBytes(jpeg)
        return v
    }

    fun dropPhoto(id: String, version: Long?) {
        if (version != null) photoFile(id, version).delete()
    }

    /** Photo d'une playlist, demandée au serveur la première fois. */
    suspend fun photo(id: String, version: Long, server: MaServer): ByteArray? {
        val f = photoFile(id, version)
        if (f.exists()) return f.readBytes()
        val jpeg = server.cover("GET", id) ?: return null
        val tmp = File(f.path + ".tmp")
        tmp.writeBytes(jpeg)
        tmp.renameTo(f)
        return jpeg
    }
}

/** Chemin de la photo d'une playlist sur le serveur. */
internal fun coverPath(id: String) = "/v1/playlists/${Uri.encode(id)}/cover"
