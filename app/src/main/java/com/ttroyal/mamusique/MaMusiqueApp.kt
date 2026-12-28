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
import kotlinx.coroutines.launch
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
    lateinit var devices: com.ttroyal.mamusique.devices.Devices
        private set
    lateinit var sync: com.ttroyal.mamusique.reco.Sync
        private set
    lateinit var updater: Updater
        private set

    /** Client HTTP de base, partagé (API, images, flux audio). */
    val http: OkHttpClient by lazy { OkHttpClient.Builder().addInterceptor(com.ttroyal.mamusique.outage.Outage.watch).build() }

    override fun onCreate() {
        super.onCreate()
        instance = this
        com.ttroyal.mamusique.player.PlayHistory.init(this)
        com.ttroyal.mamusique.api.HiddenPlaylists.init(this)
        com.ttroyal.mamusique.api.LocalFollows.init(this)
        com.ttroyal.mamusique.api.Dislikes.init(this)
        com.ttroyal.mamusique.api.HeardStyles.init(this)
        com.ttroyal.mamusique.api.Released.init(this)
        com.ttroyal.mamusique.auto.CarLink.init(this)
        com.ttroyal.mamusique.reco.SharedSettings.init(this)
        com.ttroyal.mamusique.reco.EventLog.init(this)
        com.ttroyal.mamusique.onair.OnAir.init(this)
        com.ttroyal.mamusique.playlists.PlaylistStyles.init(this)
        com.ttroyal.mamusique.playlists.PlaylistImages.init(this)
        tokenStore = TokenStore(this, http)
        auth = AuthManager(this, tokenStore, http)
        auth.requireCurrentScopes()
        api = SbApi(http, tokenStore)
        server = com.ttroyal.mamusique.server.MaServer(this, http, tokenStore)
        reco = com.ttroyal.mamusique.reco.Recommender(this, api, server)
        party = com.ttroyal.mamusique.party.PartyHost(this, api, server, reco)
        devices = com.ttroyal.mamusique.devices.Devices(this, server, party) { tokenStore.tokens.value != null }
        val secrets = com.ttroyal.mamusique.auth.SecurePrefs(this, "server")
        val syncPrefs = getSharedPreferences("sync", MODE_PRIVATE)
        sync = com.ttroyal.mamusique.reco.Sync(
            http,
            object : com.ttroyal.mamusique.reco.Sync.Store {
                override var token: String?
                    get() = secrets.getString("token")
                    set(v) = secrets.putString("token", v)
                override var cursor: Long
                    get() = syncPrefs.getLong("cursor", 0)
                    set(v) { syncPrefs.edit().putLong("cursor", v).apply() }
            },
            server.deviceName,
        ) { tokenStore.validAccessToken() }
        sync.before = { com.ttroyal.mamusique.playlists.PlaylistStyles.pushPhotos(server) }
        devices.sentTo = { sync.sent }
        devices.catchUp = sync::catchUp
        sync.onSent = devices::republish
        sync.start { tokenStore.tokens.value != null }
        if (tokenStore.tokens.value != null) kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.IO).launch { com.ttroyal.mamusique.api.HeardStyles.ask(server) }
        com.ttroyal.mamusique.outage.Outage.start(http, tokenStore::validAccessToken) { com.ttroyal.mamusique.ui.components.PageCache.clear() }
        updater = Updater(this, http)
        updater.startAutoCheck()
    }

    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader.Builder(context)
            .components {
                add(OkHttpNetworkFetcherFactory(callFactory = { http }))
                add(com.ttroyal.mamusique.playlists.PlaylistCovers.Factory())
            }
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
