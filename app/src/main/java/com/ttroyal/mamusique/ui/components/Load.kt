package com.ttroyal.mamusique.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.ttroyal.mamusique.api.Album
import com.ttroyal.mamusique.api.Artist
import com.ttroyal.mamusique.api.Playlist
import java.util.concurrent.ConcurrentHashMap
import kotlin.coroutines.cancellation.CancellationException

class LoadState<T>(
    val data: T?,
    val error: Throwable?,
    val loading: Boolean,
    val reload: () -> Unit,
)

/**
 * Cache mémoire des pages déjà chargées : revenir sur une page l'affiche tout de suite,
 * puis la met à jour en arrière-plan (stale-while-revalidate).
 */
object PageCache {
    private class Entry(val value: Any?, val at: Long)
    private val map = ConcurrentHashMap<String, Entry>()

    /** En dessous de cet âge, on ne recharge pas (évite de doubler un préchargement). */
    const val FRESH_MS = 30_000L

    @Suppress("UNCHECKED_CAST")
    fun <T> get(key: String): T? = map[key]?.value as T?
    fun ageMs(key: String): Long = map[key]?.let { System.currentTimeMillis() - it.at } ?: Long.MAX_VALUE
    fun put(key: String, value: Any?) { map[key] = Entry(value, System.currentTimeMillis()) }
    fun invalidate(key: String) { map.remove(key) }

    /** Numéro de version par clé : l'incrémenter force les écrans affichés à recharger. */
    val versions = mutableStateMapOf<String, Int>()

    /** Vide le cache de ces pages et recharge celles qui sont à l'écran. */
    fun refresh(vararg keys: String) = keys.forEach { k ->
        map.remove(k)
        versions[k] = (versions[k] ?: 0) + 1
    }
    fun clear() = map.clear()

    /** Précharge une page si elle n'est pas déjà en cache (erreurs ignorées). */
    suspend fun <T> prefetch(key: String, block: suspend () -> T) {
        if (ageMs(key) < FRESH_MS * 10) return
        try {
            put(key, block())
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
        }
    }
}

/**
 * Ce qu'on sait déjà d'un album / artiste / playlist avant d'ouvrir sa page (titre, pochette),
 * pour afficher l'en-tête immédiatement pendant le chargement.
 */
object Previews {
    val albums = ConcurrentHashMap<String, Album>()
    val artists = ConcurrentHashMap<String, Artist>()
    val playlists = ConcurrentHashMap<String, Playlist>()
}

/**
 * Charge des données identifiées par [cacheKey]. Si la page est en cache, elle s'affiche
 * immédiatement et se rafraîchit en arrière-plan ; une erreur n'est montrée que s'il n'y a
 * rien à afficher.
 */
@Composable
fun <T> rememberLoad(cacheKey: String, block: suspend () -> T): LoadState<T> {
    var data by remember(cacheKey) { mutableStateOf(PageCache.get<T>(cacheKey)) }
    var error by remember(cacheKey) { mutableStateOf<Throwable?>(null) }
    var loading by remember(cacheKey) { mutableStateOf(data == null) }
    var nonce by remember(cacheKey) { mutableIntStateOf(0) }

    val version = PageCache.versions[cacheKey] ?: 0
    LaunchedEffect(cacheKey, nonce, version) {
        if (nonce == 0 && data != null && PageCache.ageMs(cacheKey) < PageCache.FRESH_MS) {
            loading = false
            return@LaunchedEffect
        }
        loading = true
        error = null
        try {
            val v = block()
            PageCache.put(cacheKey, v)
            data = v
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (data == null) error = e
        } finally {
            loading = false
        }
    }
    return LoadState(data, error, loading) { nonce++ }
}
