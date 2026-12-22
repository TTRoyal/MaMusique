package com.ttroyal.mamusique.auto

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.graphics.Bitmap
import android.net.Uri
import android.os.ParcelFileDescriptor
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.playlists.PlaylistCovers
import kotlinx.coroutines.runBlocking
import okhttp3.Request
import java.io.File
import java.io.FileNotFoundException
import java.security.MessageDigest

/**
 * Android Auto n'affiche dans ses listes que des images locales (content://). Ce fournisseur
 * télécharge la pochette (une fois, gardée en cache) et la donne à Android Auto.
 * Non exporté : seule l'appli à qui on a accordé l'accès (Android Auto) peut le lire.
 */
class ArtworkProvider : ContentProvider() {
    override fun onCreate() = true

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        val url = uri.getQueryParameter("u")?.takeIf { it.startsWith("http") || PlaylistCovers.isOwn(it) }
            ?: throw FileNotFoundException(uri.toString())
        val ctx = context ?: throw FileNotFoundException(uri.toString())
        val dir = File(ctx.cacheDir, "auto-art").apply { mkdirs() }
        val file = File(dir, sha1(url))
        if (!file.exists() || file.length() == 0L) {
            try {
                val tmp = File(dir, file.name + ".part")
                if (PlaylistCovers.isOwn(url)) {
                    val cover = runBlocking { PlaylistCovers.bitmap(ctx, url, 320) } ?: throw FileNotFoundException(url)
                    tmp.outputStream().use { out -> cover.compress(Bitmap.CompressFormat.JPEG, 90, out) }
                } else MaMusiqueApp.instance.http.newCall(Request.Builder().url(url).build()).execute().use { res ->
                    if (!res.isSuccessful) throw FileNotFoundException("HTTP ${res.code}")
                    tmp.outputStream().use { out -> res.body.byteStream().copyTo(out) }
                }
                tmp.renameTo(file)
                trim(dir)
            } catch (e: Exception) {
                throw FileNotFoundException(e.message ?: url)
            }
        }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    /** Au-delà de 400 images, on supprime les plus anciennes. */
    private fun trim(dir: File) {
        val files = dir.listFiles()?.sortedByDescending { it.lastModified() } ?: return
        files.drop(400).forEach { it.delete() }
    }

    override fun getType(uri: Uri) = "image/*"
    override fun query(uri: Uri, p: Array<out String>?, s: String?, a: Array<out String>?, o: String?): Cursor? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, s: String?, a: Array<out String>?) = 0
    override fun update(uri: Uri, v: ContentValues?, s: String?, a: Array<out String>?) = 0

    companion object {
        fun authority(context: Context) = context.packageName + ".artwork"

        fun uriFor(context: Context, url: String): Uri = Uri.Builder()
            .scheme("content")
            .authority(authority(context))
            .appendPath(sha1(url))
            .appendQueryParameter("u", url)
            .build()

        private fun sha1(s: String) =
            MessageDigest.getInstance("SHA-1").digest(s.toByteArray()).joinToString("") { "%02x".format(it) }
    }
}
