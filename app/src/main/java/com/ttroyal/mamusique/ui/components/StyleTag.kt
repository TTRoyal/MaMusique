package com.ttroyal.mamusique.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.reco.StyleCuts
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.formatDuration

/** Style de ce titre, demandé au serveur s'il n'est pas encore connu. Null s'il est inconnu, ou si le réglage est coupé. */
@Composable
fun rememberStyle(track: Track): String? {
    if (!StyleCuts.shown) return null
    val learned by StyleCuts.learned.collectAsState()
    LaunchedEffect(track.id) { StyleCuts.find(MaMusiqueApp.instance.server, track) }
    return remember(track.id, learned) { StyleCuts.style(track.id) }
}

/** Style du titre, en étiquette dans le coin de la pochette de côté [side]. Rien s'il est inconnu. */
@Composable
fun StyleTag(style: String?, side: Dp, small: Boolean = false) {
    if (style == null) return
    Box(Modifier.size(side).padding(if (small) 7.dp else 16.dp), contentAlignment = Alignment.BottomStart) {
        Text(
            style, color = AppColors.Text, fontSize = if (small) 11.sp else 14.sp, lineHeight = if (small) 14.sp else 20.sp,
            fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier
                .background(AppColors.Bg.copy(alpha = 0.82f), RoundedCornerShape(if (small) 11.dp else 16.dp))
                .padding(horizontal = if (small) 8.dp else 14.dp, vertical = if (small) 4.dp else 6.dp),
        )
    }
}

/** Au bout d'une ligne de titre : son style s'il est connu, et sa durée dessous. */
@Composable
fun StyleAndDuration(track: Track) {
    val style = rememberStyle(track)
    Column(Modifier.padding(start = 8.dp), horizontalAlignment = Alignment.End) {
        if (style != null) {
            Text(
                style, color = AppColors.Text, fontSize = 11.sp, lineHeight = 14.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.widthIn(max = 116.dp).background(AppColors.SurfaceAlt, RoundedCornerShape(10.dp)).padding(horizontal = 8.dp, vertical = 3.dp),
            )
            Spacer(Modifier.height(3.dp))
        }
        Text(formatDuration(track.duration), color = AppColors.TextMuted, fontSize = 12.sp)
    }
}
