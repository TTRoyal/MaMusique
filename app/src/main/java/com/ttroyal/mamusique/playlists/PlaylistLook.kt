package com.ttroyal.mamusique.playlists

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Playlist
import com.ttroyal.mamusique.api.PlaylistPage
import com.ttroyal.mamusique.ui.components.PageCache
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.ConcurrentHashMap

/** Ce qu'il faut de chaque playlist pour montrer sa cover sans l'ouvrir. */
object PlaylistImages {
    /** Pochettes différentes des premiers titres (4 au plus), gardées d'un lancement à l'autre. */
    val thumbs = MutableStateFlow<Map<String, List<String>>>(emptyMap())

    /** Images données par SB'Music. */
    val own = MutableStateFlow<Map<String, String>>(emptyMap())

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO.limitedParallelism(1))
    private val oneAtATime = Mutex()
    private val asked = ConcurrentHashMap.newKeySet<String>()
    private lateinit var file: File

    fun init(context: Context) {
        file = File(context.filesDir, "playlist-thumbs.json")
        thumbs.value = runCatching {
            val o = JSONObject(file.readText())
            o.keys().asSequence().associateWith { k -> o.getJSONArray(k).let { a -> (0 until a.length()).map(a::getString) } }
        }.getOrDefault(emptyMap())
    }

    /** Playlist lue sur SB'Music. */
    fun learn(id: String, page: PlaylistPage) {
        learn(listOf(page.playlist.copy(id = id)))
        val list = page.tracks.asSequence().mapNotNull { it.thumbnail?.ifBlank { null } }.distinct().take(4).toList()
        if (thumbs.value[id] == list) return
        thumbs.update { it + (id to list) }
        scope.launch {
            runCatching { file.writeText(JSONObject().apply { thumbs.value.forEach { (k, v) -> put(k, JSONArray(v)) } }.toString()) }
        }
    }

    fun learn(playlists: List<Playlist>) {
        val images = playlists.mapNotNull { p -> p.image?.ifBlank { null }?.let { p.id to it } }
        if (images.isNotEmpty()) own.update { it + images }
    }

    /** Réglée sur l'autre appareil et jamais ouverte ici : on lit ses titres, une playlist à la fois. */
    fun want(id: String) {
        if (thumbs.value.containsKey(id) || !asked.add(id)) return
        scope.launch {
            oneAtATime.withLock {
                // Hors ligne : on réessaiera la prochaine fois qu'elle s'affiche.
                runCatching { PageCache.put("playlist:$id", MaMusiqueApp.instance.api.playlist(id)) }.onFailure { asked.remove(id) }
            }
        }
    }
}

/** Cover et couleur d'une playlist ; sans réglage : son image habituelle et pas de couleur. */
class PlaylistLook(val cover: String?, val tone: Int?) {
    val header get() = tone?.let { Color(PlaylistColors.header(it)) }
    val playerBar get() = tone?.let { Color(PlaylistColors.playerBar(it)) }
    val accent get() = tone?.let { Color(PlaylistColors.vivid(it)) }
}

private val NO_LOOK = PlaylistLook(null, null)

/** Cover d'une playlist dans une liste. */
@Composable
fun playlistCover(p: Playlist): String? {
    val styles by PlaylistStyles.all.collectAsState()
    val style = styles[p.id] ?: return p.image
    return cover(p.id, p.image, style)
}

@Composable
private fun cover(id: String, image: String?, style: PlaylistStyle): String? {
    val thumbs by PlaylistImages.thumbs.collectAsState()
    val needed = when (style.kind) {
        CoverKind.FIRST, CoverKind.MOSAIC -> true
        CoverKind.DEFAULT, CoverKind.PHOTO -> image == null
        CoverKind.DRAWN -> false
    }
    LaunchedEffect(id, needed) { if (needed) PlaylistImages.want(id) }
    return style.coverUrl(id, image, thumbs[id].orEmpty())
}

/** [draft] : réglages en cours de changement, à la place de ceux enregistrés. */
@Composable
fun rememberPlaylistLook(id: String, image: String?, draft: PlaylistStyle? = null): PlaylistLook {
    val styles by PlaylistStyles.all.collectAsState()
    val style = draft ?: styles[id] ?: return PlaylistLook(image, null)
    val url = cover(id, image, style)
    val own = style.ownColor
    return PlaylistLook(url, own ?: rememberTone(url))
}

@Composable
private fun rememberTone(url: String?): Int? {
    val context = LocalContext.current
    // En changeant de cover, on garde l'ancienne couleur jusqu'à la nouvelle.
    var tone by remember { mutableStateOf(url?.let(PlaylistCovers::knownTone)) }
    LaunchedEffect(url) {
        if (url != null) withContext(Dispatchers.Default) { PlaylistCovers.tone(context, url) }?.let { tone = it }
    }
    return tone
}

/** Couleurs du lecteur pendant une playlist réglée sur « Teinter aussi le lecteur ». */
@Composable
fun rememberPlayerLook(playlist: String?): PlaylistLook {
    val styles by PlaylistStyles.all.collectAsState()
    if (playlist == null || styles[playlist]?.tintPlayer != true) return NO_LOOK
    val images by PlaylistImages.own.collectAsState()
    return rememberPlaylistLook(playlist, images[playlist])
}
