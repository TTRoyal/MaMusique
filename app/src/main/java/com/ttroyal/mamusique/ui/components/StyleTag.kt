package com.ttroyal.mamusique.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.ui.theme.AppColors

/** Style du titre, en étiquette dans le coin de la pochette de côté [side]. Rien s'il est inconnu. */
@Composable
fun StyleTag(style: String?, side: Dp) {
    if (style == null) return
    Box(Modifier.size(side).padding(16.dp), contentAlignment = Alignment.BottomStart) {
        Text(
            style, color = AppColors.Text, fontSize = 14.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.background(AppColors.Bg.copy(alpha = 0.82f), RoundedCornerShape(16.dp)).padding(horizontal = 14.dp, vertical = 6.dp),
        )
    }
}
