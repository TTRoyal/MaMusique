package com.ttroyal.mamusique.ui.screens

import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.reco.Mix
import com.ttroyal.mamusique.ui.components.PageCache

/** « Ton mix du jour », partagé par l'accueil et la page du mix. */
suspend fun loadMix(): Mix = MaMusiqueApp.instance.reco.mix().also { PageCache.put("mix", it) }
