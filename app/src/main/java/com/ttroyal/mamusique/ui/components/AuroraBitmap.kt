package com.ttroyal.mamusique.ui.components

import android.graphics.Bitmap
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap

/** L'image de l'aurore ([Aurora.pixels]) prête à être affichée. */
fun auroraBitmap(layers: List<Aurora.Layer>, w: Int, h: Int, k: Double, bg: Int): ImageBitmap =
    Bitmap.createBitmap(Aurora.pixels(layers, w, h, k, bg), w, h, Bitmap.Config.ARGB_8888).asImageBitmap()
