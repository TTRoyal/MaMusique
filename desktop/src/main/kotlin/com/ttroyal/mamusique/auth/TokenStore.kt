package com.ttroyal.mamusique.auth

import com.ttroyal.mamusique.Config
import com.ttroyal.mamusique.system.SecureStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import okhttp3.FormBody
import okhttp3.OkHttpClient

/** Garde les tokens OAuth (chiffrés par Windows) et les rafraîchit quand il faut. */
class TokenStore(private val http: OkHttpClient) {
    private val json = Json { ignoreUnknownKeys = true }
    private val mutex = Mutex()

    private val _tokens = MutableStateFlow(load())
    val tokens: StateFlow<Tokens?> = _tokens.asStateFlow()

    private fun load(): Tokens? =
        SecureStore.get(KEY)?.let { runCatching { json.decodeFromString<Tokens>(it) }.getOrNull() }

    fun save(t: Tokens?) {
        SecureStore.put(KEY, t?.let { json.encodeToString(Tokens.serializer(), it) })
        _tokens.value = t
    }

    /** Renvoie un access token valide, rafraîchi s'il expire dans moins d'une minute. */
    suspend fun validAccessToken(): String? {
        val t = _tokens.value ?: return null
        if (t.expiresAt - System.currentTimeMillis() > 60_000) return t.accessToken
        return refresh(t.accessToken)?.accessToken
    }

    fun validAccessTokenBlocking(): String? = runBlocking { validAccessToken() }

    suspend fun refresh(staleAccessToken: String?): Tokens? = mutex.withLock {
        val current = _tokens.value ?: return null
        if (staleAccessToken != null && current.accessToken != staleAccessToken) return current
        val refreshToken = current.refreshToken ?: run { save(null); return null }
        val body = FormBody.Builder()
            .add("grant_type", "refresh_token")
            .add("refresh_token", refreshToken)
            .add("client_id", Config.CLIENT_ID)
            .build()
        val next = withContext(Dispatchers.IO) {
            runCatching { OAuth.tokenRequest(http, body, previousRefreshToken = refreshToken) }.getOrNull()
        }
        when (next) {
            null -> null
            OAuth.REJECTED -> { save(null); null }
            else -> { save(next); next }
        }
    }

    private companion object { const val KEY = "tokens" }
}
