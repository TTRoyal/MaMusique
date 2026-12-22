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
import coil3.request.crossfade
import okhttp3.OkHttpClient
import okio.Path.Companion.toOkioPath

/** Point d'entrée : crée les objets partagés par toute l'app (pas de framework d'injection). */
class MaMusiqueApp : Application(), SingletonImageLoader.Factory {

    lateinit var tokenStore: TokenStore
        private set
    lateinit var auth: AuthManager
        private set
    lateinit var api: SbApi
        private set
    lateinit var reco: com.ttroyal.mamusique.reco.Recommender
        private set
    lateinit var server: com.ttroyal.mamusique.server.MaServer
        private set
    lateinit var party: com.ttroyal.mamusique.party.PartyHost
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
        com.ttroyal.mamusique.api.Dislikes.init(this)
        com.ttroyal.mamusique.reco.EventLog.init(this)
        tokenStore = TokenStore(this, http)
        auth = AuthManager(this, tokenStore, http)
        auth.requireCurrentScopes()
        api = SbApi(http, tokenStore)
        reco = com.ttroyal.mamusique.reco.Recommender(this, api)
        server = com.ttroyal.mamusique.server.MaServer(this, http, tokenStore)
        party = com.ttroyal.mamusique.party.PartyHost(this, api, server)
        updater = Updater(this, http)
        updater.startAutoCheck()
    }

    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader.Builder(context)
            .components { add(OkHttpNetworkFetcherFactory(callFactory = { http })) }
            // Pochettes et photos affichées sans attente : gros cache mémoire + cache disque,
            // et pas de fondu d'apparition.
            .memoryCache {
                coil3.memory.MemoryCache.Builder()
                    .maxSizePercent(context, 0.30)
                    .build()
            }
            .diskCache {
                coil3.disk.DiskCache.Builder()
                    .directory(context.cacheDir.resolve("images").toOkioPath())
                    .maxSizeBytes(512L * 1024 * 1024)
                    .build()
            }
            .crossfade(false)
            .build()

    companion object {
        lateinit var instance: MaMusiqueApp
            private set
    }
}
