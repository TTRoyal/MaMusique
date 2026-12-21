package com.ttroyal.mamusique.ui.components

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioManager
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeDown
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import com.ttroyal.mamusique.ui.theme.AppColors

/** Volume média du système, synchronisé avec les boutons physiques. */
@Composable
fun VolumeBar(modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val audio = remember { context.getSystemService(Context.AUDIO_SERVICE) as AudioManager }
    val max = remember { audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1) }
    var volume by remember { mutableIntStateOf(audio.getStreamVolume(AudioManager.STREAM_MUSIC)) }
    var beforeMute by remember { mutableIntStateOf(maxOf(1, max / 3)) }

    DisposableEffect(audio) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context?, intent: Intent?) {
                volume = audio.getStreamVolume(AudioManager.STREAM_MUSIC)
            }
        }
        ContextCompat.registerReceiver(
            context, receiver, IntentFilter("android.media.VOLUME_CHANGED_ACTION"),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        onDispose { runCatching { context.unregisterReceiver(receiver) } }
    }

    fun set(v: Int) {
        val c = v.coerceIn(0, max)
        volume = c
        runCatching { audio.setStreamVolume(AudioManager.STREAM_MUSIC, c, 0) }
    }

    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = {
            if (volume > 0) { beforeMute = volume; set(0) } else set(beforeMute)
        }) {
            Icon(
                when {
                    volume == 0 -> Icons.AutoMirrored.Filled.VolumeOff
                    volume < max / 2 -> Icons.AutoMirrored.Filled.VolumeDown
                    else -> Icons.AutoMirrored.Filled.VolumeUp
                },
                if (volume == 0) "Réactiver le son" else "Couper le son",
                tint = AppColors.OnHeaderMuted,
                modifier = Modifier.size(22.dp),
            )
        }
        Slider(
            value = volume.toFloat(),
            onValueChange = { set(Math.round(it)) },
            valueRange = 0f..max.toFloat(),
            colors = SliderDefaults.colors(
                thumbColor = AppColors.Text,
                activeTrackColor = AppColors.Text,
                inactiveTrackColor = AppColors.ProgressTrack,
                activeTickColor = androidx.compose.ui.graphics.Color.Transparent,
                inactiveTickColor = androidx.compose.ui.graphics.Color.Transparent,
            ),
            modifier = Modifier.weight(1f).semantics { contentDescription = "Volume" },
        )
        IconButton(onClick = { set(volume + 1) }) {
            Icon(Icons.AutoMirrored.Filled.VolumeUp, "Monter le volume", tint = AppColors.OnHeaderMuted, modifier = Modifier.size(22.dp))
        }
    }
}
