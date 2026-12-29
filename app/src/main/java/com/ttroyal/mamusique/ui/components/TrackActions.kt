package com.ttroyal.mamusique.ui.components

import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.Podcasts
import androidx.compose.material.icons.filled.RemoveCircleOutline
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Playlist
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.onair.Show
import com.ttroyal.mamusique.onair.isOnAir
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.launch

/** Ouvre le menu d'un titre (appui long ou bouton ⋮). */
class TrackActions(val open: (Track, playlistId: String?) -> Unit)

val LocalTrackActions = staticCompositionLocalOf<TrackActions?> { null }

/** Appui long sur un titre : son menu. `null` s'il n'y a pas de titre ici, ou pas de menu dans cet écran. */
@Composable
fun trackMenu(track: Track?): (() -> Unit)? {
    val actions = LocalTrackActions.current ?: return null
    return track?.let { t -> { actions.open(t, null) } }
}

/** Id de la playlist affichée, pour proposer « Retirer de cette playlist ». */
val LocalPlaylistContext = compositionLocalOf<String?> { null }

/** Clés de cache à recharger quand les playlists changent. */
fun refreshPlaylists(vararg playlistIds: String) {
    PageCache.refresh("myPlaylists", "library", "home", *playlistIds.map { "playlist:$it" }.toTypedArray())
}

/**
 * Fournit [LocalTrackActions] à [content] et affiche le menu du titre choisi :
 * lire après, ajouter à une playlist (ou en créer une), retirer, aller à l'album / l'artiste.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TrackActionsHost(
    api: SbApi,
    player: PlayerConnection,
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
    content: @Composable () -> Unit,
) {
    var selected by remember { mutableStateOf<Pair<Track, String?>?>(null) }
    var picking by remember { mutableStateOf(false) }
    var creating by remember { mutableStateOf(false) }
    val actions = remember { TrackActions { t, pid -> selected = t to pid; picking = false } }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    fun toast(msg: String, long: Boolean = false) =
        Toast.makeText(context, msg, if (long) Toast.LENGTH_LONG else Toast.LENGTH_SHORT).show()

    CompositionLocalProvider(LocalTrackActions provides actions) { content() }

    val sel = selected
    if (sel != null) {
        val (track, playlistId) = sel
        val close = { selected = null; picking = false }
        ModalBottomSheet(
            onDismissRequest = close,
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
            containerColor = AppColors.Surface,
        ) {
            Row(Modifier.padding(horizontal = 18.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Artwork(track.thumbnail, 52.dp, seed = track.id)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(track.title, fontWeight = FontWeight.Bold, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(track.artist, color = AppColors.TextMuted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Spacer(Modifier.padding(top = 8.dp))
            if (!picking) {
                if (!track.isOnAir) SheetItem(Icons.AutoMirrored.Filled.PlaylistAdd, "Ajouter à une playlist") { picking = true }
                SheetItem(Icons.AutoMirrored.Filled.QueueMusic, "Lire après") {
                    player.playNext(track); close(); toast("Sera lu juste après")
                }
                if (playlistId != null) {
                    SheetItem(Icons.Filled.RemoveCircleOutline, "Retirer de cette playlist") {
                        close()
                        scope.launch {
                            runCatching { api.removeFromPlaylist(playlistId, track.id) }
                                .onSuccess { refreshPlaylists(playlistId); toast("Retiré de la playlist") }
                                .onFailure { toast(it.message ?: "Impossible de retirer le titre") }
                        }
                    }
                }
                val openShow = LocalOpenShow.current
                Show.of(track)?.let { show -> SheetItem(Icons.Filled.Podcasts, "Voir le podcast") { close(); openShow?.invoke(show) } }
                track.albumId?.takeIf { !track.isOnAir }?.let { id -> SheetItem(Icons.Filled.Album, "Voir l’album") { close(); onAlbum(id) } }
                val openArtist = LocalOpenArtist.current
                if (track.artistId != null) SheetItem(Icons.Filled.Person, "Voir l’artiste") { close(); onArtist(track.artistId) }
                else if (!track.isOnAir && track.artist.isNotBlank() && openArtist != null) SheetItem(Icons.Filled.Person, "Voir l’artiste") { close(); openArtist(null, track.artist, track.id) }
            } else {
                val load = rememberLoad("myPlaylists") { api.myPlaylists() }
                SheetItem(Icons.Filled.Add, "Nouvelle playlist") { creating = true }
                when {
                    load.data == null && load.loading -> repeat(4) { TrackRowSkeleton() }
                    load.data == null -> EmptyText(load.error?.message ?: "Impossible de charger tes playlists.")
                    else -> LazyColumn(Modifier.heightIn(max = 420.dp)) {
                        items(load.data, key = { it.id }) { p ->
                            PlaylistPickRow(p) {
                                close()
                                scope.launch {
                                    runCatching { api.addToPlaylist(p.id, listOf(track.id)) }
                                        .onSuccess { refreshPlaylists(p.id); toast("Ajouté à « ${p.name} »") }
                                        .onFailure { toast(it.message ?: "Impossible d’ajouter le titre", long = true) }
                                }
                            }
                        }
                    }
                }
            }
            Spacer(Modifier.padding(bottom = 24.dp))
        }
    }

    if (creating) {
        val t = selected?.first
        CreatePlaylistDialog(onDismiss = { creating = false }) { name ->
            creating = false
            selected = null
            scope.launch {
                runCatching {
                    val p = api.createPlaylist(name)
                    if (t != null && p.id.isNotEmpty()) api.addToPlaylist(p.id, listOf(t.id))
                    p
                }
                    .onSuccess { p -> refreshPlaylists(p.id); toast("Playlist « ${p.name} » créée") }
                    .onFailure { toast(it.message ?: "Impossible de créer la playlist") }
            }
        }
    }
}

@Composable
private fun SheetItem(icon: ImageVector, label: String, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, tint = AppColors.Text, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(16.dp))
        Text(label, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun PlaylistPickRow(p: Playlist, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(com.ttroyal.mamusique.playlists.playlistCover(p), 48.dp, seed = p.id)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(p.name, fontWeight = FontWeight.SemiBold, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            p.count?.let { Text(titles(it), color = AppColors.TextMuted, fontSize = 12.sp) }
        }
    }
}

/** Boîte de dialogue « Nouvelle playlist » (nom). */
@Composable
fun CreatePlaylistDialog(
    onDismiss: () -> Unit,
    title: String = "Nouvelle playlist",
    confirm: String = "Créer",
    initial: String = "",
    onCreate: (String) -> Unit,
) {
    var name by remember { mutableStateOf(initial) }
    val valid = name.isNotBlank()
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = AppColors.Surface,
        title = { Text(title, fontWeight = FontWeight.ExtraBold) },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it.take(100) },
                singleLine = true,
                placeholder = { Text("Ma playlist n°1", color = AppColors.TextMuted) },
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { if (valid) onCreate(name.trim()) }),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = AppColors.Accent,
                    unfocusedBorderColor = AppColors.SurfaceAlt,
                    cursorColor = AppColors.Accent,
                    focusedTextColor = AppColors.Text,
                    unfocusedTextColor = AppColors.Text,
                ),
            )
        },
        confirmButton = {
            TextButton(onClick = { onCreate(name.trim()) }, enabled = valid) {
                Text(confirm, color = if (valid) AppColors.Accent else AppColors.TextMuted, fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Annuler", color = AppColors.TextMuted) } },
    )
}

/** Tuile « Titres likés » (bleu fixe + cœur), réutilisée dans l'accueil et la bibliothèque. */
@Composable
fun LikedTile(size: androidx.compose.ui.unit.Dp, radius: androidx.compose.ui.unit.Dp) {
    Box(
        Modifier.size(size).clip(RoundedCornerShape(radius)).background(AppColors.Liked),
        contentAlignment = Alignment.Center,
    ) { Icon(androidx.compose.material.icons.Icons.Filled.Favorite, null, tint = AppColors.Text, modifier = Modifier.size(size / 2.4f)) }
}
