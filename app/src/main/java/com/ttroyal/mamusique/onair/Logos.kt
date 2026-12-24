package com.ttroyal.mamusique.onair

import com.ttroyal.mamusique.MaMusiqueApp
import java.text.Normalizer

/**
 * L'annuaire n'a souvent qu'une petite icône : les grands logos des radios françaises, communs aux
 * trois apps (web/public/radios/logos.txt). Mêmes règles que `logo` dans pc/src/onair.rs.
 */
object Logos {
    private class Logo(val name: String, val exact: Boolean, val url: String)

    private val all: List<Logo> by lazy {
        val lines = runCatching { MaMusiqueApp.instance.assets.open("logos.txt").bufferedReader().use { it.readLines() } }.getOrDefault(emptyList())
        lines.filter { it.isNotBlank() && !it.startsWith("#") }.flatMap { line ->
            val words = line.trim().split(Regex("\\s+"))
            words.dropLast(1).map { Logo(it.removePrefix("="), it.startsWith("="), words.last()) }
        }.sortedByDescending { it.name.length }
    }

    private val SIZE = Regex("(\\d{2,4})x\\1(?!\\d)")
    private fun plain(s: String) = Normalizer.normalize(s, Normalizer.Form.NFD).lowercase().filter { it in 'a'..'z' || it in '0'..'9' }

    /** Grand logo connu de cette radio, sinon l'image de l'annuaire. */
    fun of(name: String, image: String?): String? {
        // L'annuaire a parfois un logo propre à la webradio, assez grand.
        val declared = image?.let { SIZE.find(it) }?.groupValues?.get(1)?.toIntOrNull() ?: 0
        if (declared >= 300) return image
        val key = plain(name)
        val short = if (key.startsWith("radio")) key.removePrefix("radio") else key.removePrefix("le")
        return listOf(key, short).firstNotNullOfOrNull { k -> all.firstOrNull { if (it.exact) k == it.name else k.startsWith(it.name) } }?.url ?: image
    }
}
