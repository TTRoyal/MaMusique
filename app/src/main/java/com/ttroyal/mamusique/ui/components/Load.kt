package com.ttroyal.mamusique.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlin.coroutines.cancellation.CancellationException

class LoadState<T>(
    val data: T?,
    val error: Throwable?,
    val loading: Boolean,
    val reload: () -> Unit,
)

/** Charge des données au premier affichage (et quand [keys] change), avec « recharger ». */
@Composable
fun <T> rememberLoad(vararg keys: Any?, block: suspend () -> T): LoadState<T> {
    var data by remember(*keys) { mutableStateOf<T?>(null) }
    var error by remember(*keys) { mutableStateOf<Throwable?>(null) }
    var loading by remember(*keys) { mutableStateOf(true) }
    var nonce by remember { mutableIntStateOf(0) }

    LaunchedEffect(*keys, nonce) {
        loading = true
        error = null
        try {
            data = block()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            error = e
        } finally {
            loading = false
        }
    }
    return LoadState(data, error, loading) { nonce++ }
}
