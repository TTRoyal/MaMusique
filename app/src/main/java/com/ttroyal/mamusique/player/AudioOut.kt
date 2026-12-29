package com.ttroyal.mamusique.player

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Build
import org.json.JSONObject

/** D'où sort le son et à quel volume, pour le journal des écoutes. Jamais le nom de l'appareil relié. */
internal object AudioOut {
    private val BLUETOOTH = setOf(
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, AudioDeviceInfo.TYPE_BLUETOOTH_SCO,
        AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_BLE_SPEAKER, AudioDeviceInfo.TYPE_BLE_BROADCAST,
    )
    private val WIRED = setOf(
        AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_LINE_ANALOG,
        AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_USB_DEVICE,
    )

    /** Ajoute à [o] `output` (« bluetooth », « wired », « speaker » ou « other ») et `volume` (0 à 1). */
    fun describe(context: Context, o: JSONObject) {
        val audio = context.getSystemService(AudioManager::class.java)
        val max = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
        if (max > 0) o.put("volume", Math.round(audio.getStreamVolume(AudioManager.STREAM_MUSIC) * 100.0 / max) / 100.0)
        o.put("output", output(types(audio)))
    }

    private fun types(audio: AudioManager): Set<Int> {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val music = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()
            return audio.getAudioDevicesForAttributes(music).mapTo(HashSet()) { it.type }
        }
        // Avant Android 13, on ne sait que ce qui est relié : le son y passe presque toujours.
        return audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS).mapTo(HashSet()) { it.type }
    }

    private fun output(types: Set<Int>) = when {
        types.any { it in BLUETOOTH } -> "bluetooth"
        types.any { it in WIRED } -> "wired"
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER in types -> "speaker"
        else -> "other"
    }
}
