package com.ttroyal.mamusique.ui.components

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.BuildConfig
import com.ttroyal.mamusique.api.ApiQuota
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.update.UpdateChannel
import kotlinx.coroutines.delay

/** Compteur discret des requêtes SB'Music, version Bêta seulement. Même règle que quota.rs (PC) et quota-ui.js (web). */
private object QuotaDisplay {
    val available = UpdateChannel.built == UpdateChannel.DEV || BuildConfig.DEBUG
    private var on by mutableStateOf<Boolean?>(null)

    private fun prefs(context: Context) = context.getSharedPreferences("home", Context.MODE_PRIVATE)
    fun shown(context: Context): Boolean = available && (on ?: prefs(context).getBoolean("show_quota", true))
    fun set(context: Context, value: Boolean) {
        on = value
        prefs(context).edit().putBoolean("show_quota", value).apply()
    }
}

/** Requêtes des 30 dernières secondes et pause restante, relues deux fois par seconde. */
@Composable
private fun quotaUsed(): Pair<Int, Long> {
    var used by remember { mutableStateOf(ApiQuota.shared.used()) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(500)
            used = ApiQuota.shared.used()
        }
    }
    return used
}

private fun pauseSeconds(ms: Long) = (ms + 999) / 1000

/** Petit badge posé sur le bord de l'avatar, sans lui prendre de place ([modifier] : la taille de l'avatar) : ambre quand les pages attendent, corail quand SB'Music demande une pause. */
@Composable
fun QuotaBadge(modifier: Modifier = Modifier) {
    if (!QuotaDisplay.shown(LocalContext.current)) return
    val (count, pause) = quotaUsed()
    Box(modifier, contentAlignment = Alignment.BottomCenter) {
        Text(
            if (pause > 0) "Pause ${pauseSeconds(pause)} s" else "$count/${ApiQuota.LIMIT}",
            color = when {
                pause > 0 -> Color(0xFFFF9A8A)
                count >= ApiQuota.LIMIT - ApiQuota.KEPT -> Color(0xFFE9B44C)
                else -> AppColors.Text
            },
            fontSize = 10.sp,
            lineHeight = 14.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            softWrap = false,
            modifier = Modifier
                .wrapContentWidth(Alignment.CenterHorizontally, unbounded = true)
                .offset(y = 9.dp)
                .background(AppColors.SurfaceAlt, RoundedCornerShape(9.dp))
                .border(2.dp, AppColors.Bg, RoundedCornerShape(9.dp))
                .padding(horizontal = 7.dp, vertical = 2.dp),
        )
    }
}

/** Ligne du menu de l'avatar : le détail, et la case pour masquer le badge. */
@Composable
fun QuotaMenuItem() {
    if (!QuotaDisplay.available) return
    val context = LocalContext.current
    val shown = QuotaDisplay.shown(context)
    val (count, pause) = quotaUsed()
    DropdownMenuItem(
        text = {
            Column {
                Text("Compteur de requêtes")
                Text(
                    if (pause > 0) "SB'Music demande une pause de ${pauseSeconds(pause)} s"
                    else "$count sur ${ApiQuota.LIMIT} en 30 s · Bêta seulement",
                    color = AppColors.TextMuted,
                    fontSize = 12.sp,
                )
            }
        },
        trailingIcon = {
            Checkbox(checked = shown, onCheckedChange = null, colors = CheckboxDefaults.colors(checkedColor = AppColors.Accent, checkmarkColor = AppColors.OnAccent))
        },
        onClick = { QuotaDisplay.set(context, !shown) },
    )
}
