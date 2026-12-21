package com.ttroyal.mamusique

import android.app.Application
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.auth.AuthManager
import com.ttroyal.mamusique.auth.TokenStore
import com.ttroyal.mamusique.update.Updater
import okhttp3.OkHttpClient

/** Point d'entrée : crée les objets partagés par toute l'app (pas de framework d'injection). */
class MaMusiqueApp : Application(), SingletonImageLoader.Factory {

    lateinit var tokenStore: TokenStore
        private set
    lateinit var auth: AuthManager
        private set
    lateinit var api: SbApi
        private set
    lateinit var updater: Updater
        private set

    /** Client HTTP de base, partagé (API, images, flux audio). */
    val http: OkHttpClient by lazy { OkHttpClient() }

    override fun onCreate() {
        super.onCreate()
        instance = this
        com.ttroyal.mamusique.player.PlayHistory.init(this)
        com.ttroyal.mamusique.api.HiddenPlaylists.init(this)
        com.ttroyal.mamusique.api.LocalFollows.init(this)
        tokenStore = TokenStore(this, http)
        auth = AuthManager(this, tokenStore, http)
        auth.requireCurrentScopes()
        api = SbApi(http, tokenStore)
        updater = Updater(this, http)
        updater.startAutoCheck()
    }

    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader.Builder(context)
            .components { add(OkHttpNetworkFetcherFactory(callFactory = { http })) }
            .build()

    companion object {
        lateinit var instance: MaMusiqueApp
            private set
    }
}
