package com.ttroyal.mamusique.ui.screens

import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.Dislikes
import com.ttroyal.mamusique.reco.Mix
import com.ttroyal.mamusique.reco.Weekly
import com.ttroyal.mamusique.ui.components.PageCache

/** Les playlists de la semaine, partagées par l'accueil et leur page. */
suspend fun loadWeek(): List<Weekly> = MaMusiqueApp.instance.reco.week()

/** « Ton mix du jour », partagé par l'accueil et la page du mix. */
suspend fun loadMix(): Mix = MaMusiqueApp.instance.reco.mix().also { PageCache.put("mix", it) }

/** Le mix sans les « Je n'aime pas », mis à jour dès que l'un d'eux arrive d'un autre appareil. */
@Composable
fun Mix.withoutDisliked(): Mix {
    val no by Dislikes.ids.collectAsState()
    return remember(this, no) { Mix(tracks.filter { it.id !in no }, fromApi, note) }
}
