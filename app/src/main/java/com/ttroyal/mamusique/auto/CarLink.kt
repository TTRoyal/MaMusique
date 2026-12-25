package com.ttroyal.mamusique.auto

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.util.Log
import androidx.core.content.ContextCompat
import java.util.concurrent.Executors

/**
 * Téléphone relié à Android Auto ou non. C'est Android Auto qui répond, par la même voie que
 * `androidx.car.app.connection.CarConnection`, sans ajouter cette bibliothèque pour une question.
 */
object CarLink {
    @Volatile var connected = false
        private set

    private const val COLUMN = "CarConnectionState"
    private const val CHANGED = "androidx.car.app.connection.action.CAR_CONNECTION_UPDATED"
    private val STATE = Uri.parse("content://androidx.car.app.connection")
    private val io = Executors.newSingleThreadExecutor()

    fun init(context: Context) {
        val app = context.applicationContext
        val changed = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) = ask(app)
        }
        ContextCompat.registerReceiver(app, changed, IntentFilter(CHANGED), ContextCompat.RECEIVER_EXPORTED)
        ask(app)
    }

    private fun ask(app: Context) = io.execute {
        connected = try {
            // Pas de réponse : Android Auto n'est pas installé.
            app.contentResolver.query(STATE, arrayOf(COLUMN), null, null, null)?.use {
                val column = it.getColumnIndex(COLUMN)
                column >= 0 && it.moveToNext() && it.getInt(column) != 0
            } ?: false
        } catch (e: RuntimeException) {
            Log.w("CarLink", "état inconnu", e)
            false
        }
    }
}
