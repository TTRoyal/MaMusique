package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Found
import com.ttroyal.mamusique.api.Genre
import com.ttroyal.mamusique.api.Genres
import com.ttroyal.mamusique.api.HeardStyles
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.playlists.PlaylistColors
import com.ttroyal.mamusique.playlists.playlistCover
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.pagePadding
import com.ttroyal.mamusique.ui.components.trackMenu
import com.ttroyal.mamusique.ui.theme.AppColors

/** Page Recherche avant la frappe : les recherches récentes, puis les styles à parcourir. */
@Composable
fun SearchHome(player: PlayerConnection, recent: List<Found>, onOpen: (Found) -> Unit, onRemove: (Found) -> Unit, onClear: () -> Unit, onGenre: (String) -> Unit) {
    // Rangés à l'ouverture de la page, pas pendant qu'elle est affichée.
    val styles = remember { Genres.byTaste(HeardStyles.names()) }
    LaunchedEffect(Unit) { HeardStyles.ask(MaMusiqueApp.instance.server) }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = pagePadding()) {
        if (recent.isNotEmpty()) {
            item(key = "recentes") { SectionTitle("Recherches récentes", "Effacer", onClear) }
            items(recent, key = { it.key }) { RecentRow(it, { onOpen(it) }, { onRemove(it) }) }
        }
        item(key = "styles") { SectionTitle("Parcourir par style") }
        items(styles.chunked(2), key = { it[0].id }) { pair -> GenrePair(pair, player, onGenre) }
    }
}

/** Deux styles côte à côte. */
@Composable
internal fun GenrePair(pair: List<Genre>, player: PlayerConnection, onGenre: (String) -> Unit) {
    val st by player.state.collectAsState()
    // Le style en cours ; une playlist du même nom ne compte pas.
    val style = st.source?.takeIf { st.current != null && st.playlist == null }
    Row(Modifier.padding(start = 18.dp, end = 18.dp, bottom = 10.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        pair.forEach { g -> GenreTile(g, Modifier.weight(1f), playing = if (style == g.name) st.isPlaying else null, onToggle = player::toggle) { onGenre(g.id) } }
    }
}

@Composable
private fun RecentRow(f: Found, onOpen: () -> Unit, onRemove: () -> Unit) {
    val kind = when (f) {
        is Found.OfArtist -> "Artiste"
        is Found.OfAlbum -> "Album"
        is Found.OfPlaylist -> "Playlist"
        is Found.OfTrack -> "Titre"
    }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 58.dp)
            .combinedClickable(onClick = onOpen, onLongClick = trackMenu((f as? Found.OfTrack)?.t))
            .padding(start = 18.dp, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Artwork(if (f is Found.OfPlaylist) playlistCover(f.p) else f.image, 46.dp, round = f is Found.OfArtist, seed = f.title)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(f.title, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(listOfNotNull(kind, f.by?.ifBlank { null }).joinToString(" · "), fontSize = 12.sp, color = AppColors.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(onClick = onRemove) { Icon(Icons.Filled.Close, "Retirer ${f.title}", tint = AppColors.TextMuted, modifier = Modifier.size(18.dp)) }
    }
}

/** [playing] : le style est en cours, en lecture ou en pause ; `null` : il ne l'est pas, pas de bouton. */
@Composable
private fun GenreTile(g: Genre, modifier: Modifier, playing: Boolean?, onToggle: () -> Unit, onClick: () -> Unit) {
    Box(
        modifier
            .height(88.dp)
            .clip(RoundedCornerShape(18.dp))
            .background(Color(PlaylistColors.tile(PlaylistColors.parse(g.color)!!)))
            .clickable(role = Role.Button, onClick = onClick),
    ) {
        // La cover dépasse du coin, penchée.
        Artwork(g.cover, 76.dp, Modifier.align(Alignment.BottomEnd).offset(15.dp, 15.dp).rotate(-16f), radius = 14.dp)
        Text(
            g.name, fontSize = 15.sp, lineHeight = 18.sp, fontWeight = FontWeight.ExtraBold,
            // Texte agrandi dans les réglages du téléphone : toute la largeur, pour ne pas couper un mot.
            modifier = Modifier.fillMaxWidth(if (LocalDensity.current.fontScale > 1.15f) 1f else 0.68f).padding(start = 14.dp, top = 12.dp),
        )
        if (playing != null) Box(
            Modifier.align(Alignment.BottomEnd).padding(8.dp).size(44.dp).clip(RoundedCornerShape(15.dp)).background(AppColors.Accent).clickable(role = Role.Button, onClick = onToggle),
            contentAlignment = Alignment.Center,
        ) { Icon(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playing) "Mettre en pause ${g.name}" else "Reprendre ${g.name}", tint = AppColors.OnAccent, modifier = Modifier.size(24.dp)) }
    }
}
