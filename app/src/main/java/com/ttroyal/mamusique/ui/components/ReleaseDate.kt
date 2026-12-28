package com.ttroyal.mamusique.ui.components

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Released
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.onair.isOnAir
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.delay

/** Date de sortie dans une ligne de liste, après l'artiste ou l'album ([after]). Rien tant qu'elle est inconnue. */
@Composable
fun ReleaseDate(track: Track, after: String?) {
    var date by remember(track.id) { mutableStateOf(Released.known(track)) }
    LaunchedEffect(track.id) {
        if (track.isOnAir || date != null) return@LaunchedEffect
        delay(150) // rien à demander pour les lignes passées vite
        date = Released.forRow(track)
    }
    val text = date?.let { Released.text(it) } ?: return
    Text(if (after.isNullOrBlank()) text else " · $text", color = AppColors.TextMuted, fontSize = 12.sp, maxLines = 1, softWrap = false)
}
