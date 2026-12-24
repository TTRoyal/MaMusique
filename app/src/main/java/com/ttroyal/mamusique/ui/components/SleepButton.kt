package com.ttroyal.mamusique.ui.components

import android.os.SystemClock
import android.widget.Toast
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.onair.isPodcast
import com.ttroyal.mamusique.onair.isRadio
import com.ttroyal.mamusique.player.Sleep
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.delay

/** La lune du lecteur : choisir quand la musique s'arrête, et voir le temps qui reste. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SleepButton(sleep: Sleep?, track: Track, accent: Color, onSet: (Sleep?) -> Unit) {
    val context = LocalContext.current
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(sleep) {
        while (true) {
            now = SystemClock.elapsedRealtime()
            if (sleep !is Sleep.At) break
            delay(1_000)
        }
    }
    var open by remember { mutableStateOf(false) }
    val what = if (track.isPodcast) "de l’épisode" else "du titre"
    fun status(s: Sleep) = if (s == Sleep.End) "La musique s’arrête à la fin $what." else "La musique s’arrête dans ${s.short(SystemClock.elapsedRealtime())}."

    Row(
        Modifier.heightIn(min = 48.dp).widthIn(min = 48.dp).clip(CircleShape)
            .clickable(role = Role.Button, onClickLabel = "Régler le minuteur") { open = true }.padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Filled.Bedtime, "Minuteur de sommeil", tint = if (sleep != null) accent else AppColors.Text, modifier = Modifier.size(22.dp))
        if (sleep != null) Text(sleep.short(now), color = accent, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1, modifier = Modifier.padding(start = 4.dp))
    }

    if (open) ModalBottomSheet(
        onDismissRequest = { open = false },
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = AppColors.Surface,
    ) {
        fun pick(s: Sleep?) {
            open = false
            onSet(s)
            Toast.makeText(context, s?.let(::status) ?: "Minuteur enlevé", Toast.LENGTH_SHORT).show()
        }
        Text("Minuteur de sommeil", fontSize = 18.sp, fontWeight = FontWeight.ExtraBold, modifier = Modifier.padding(horizontal = 18.dp))
        Text(
            sleep?.let(::status) ?: "Le son baisse doucement, puis la musique s’arrête.",
            color = AppColors.TextMuted, fontSize = 13.sp, modifier = Modifier.padding(start = 18.dp, end = 18.dp, top = 4.dp, bottom = 8.dp),
        )
        for (m in Sleep.CHOICES) Choice(Icons.Filled.Bedtime, if (m == 60) "1 heure" else "$m minutes") { pick(Sleep.after(m, SystemClock.elapsedRealtime())) }
        if (!track.isRadio) Choice(if (sleep == Sleep.End) Icons.Filled.Check else Icons.Filled.MusicNote, "Fin $what") { pick(Sleep.End) }
        if (sleep != null) Choice(Icons.Filled.Close, "Enlever le minuteur") { pick(null) }
        Spacer(Modifier.navigationBarsPadding())
    }
}

@Composable
private fun Choice(icon: ImageVector, label: String, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).padding(horizontal = 18.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, tint = AppColors.Text, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(16.dp))
        Text(label, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
    }
}
