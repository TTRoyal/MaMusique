package com.ttroyal.mamusique.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.text.font.FontFamily
import com.ttroyal.mamusique.BuildConfig
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.ui.components.Previews
import com.ttroyal.mamusique.api.SearchResults
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.components.Artwork
import com.ttroyal.mamusique.ui.components.EmptyText
import com.ttroyal.mamusique.ui.components.SectionTitle
import com.ttroyal.mamusique.ui.components.TrackRow
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

@Composable
fun SearchScreen(
    api: SbApi,
    player: PlayerConnection,
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
) {
    val state by player.state.collectAsState()
    var query by rememberSaveable { mutableStateOf("") }
    var results by remember { mutableStateOf<SearchResults?>(null) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    // Recherche « debouncée » : on attend 400 ms sans frappe (limite de 40 req / 30 s).
    LaunchedEffect(query) {
        val q = query.trim()
        if (q.length < 2) {
            results = null; error = null; loading = false
            return@LaunchedEffect
        }
        delay(400)
        loading = true
        try {
            results = api.search(q)
            error = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            error = e.message ?: "Erreur"
        } finally {
            loading = false
        }
    }

    Column(Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            placeholder = { Text("Titres, artistes, albums") },
            leadingIcon = { Icon(Icons.Filled.Search, null) },
            trailingIcon = {
                if (loading) CircularProgressIndicator(Modifier.padding(12.dp), strokeWidth = 2.dp, color = AppColors.TextMuted)
                else if (query.isNotEmpty()) IconButton(onClick = { query = "" }) { Icon(Icons.Filled.Close, "Effacer") }
            },
            singleLine = true,
            shape = RoundedCornerShape(10.dp),
            colors = OutlinedTextFieldDefaults.colors(
                focusedContainerColor = AppColors.Surface,
                unfocusedContainerColor = AppColors.Surface,
                focusedBorderColor = AppColors.Accent,
                unfocusedBorderColor = AppColors.Surface,
            ),
            modifier = Modifier.fillMaxWidth().padding(16.dp),
        )

        val r = results
        when {
            error != null -> EmptyText(error!!)
            r == null -> EmptyText("Tape au moins 2 lettres pour chercher.")
            r.tracks.isEmpty() && r.artists.isEmpty() && r.albums.isEmpty() -> Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
            ) {
                EmptyText("Aucun résultat.")
                // Diagnostic (builds de debug) : la réponse brute de l'API, à copier ou capturer.
                if (BuildConfig.DEBUG && r.raw != null) {
                    SelectionContainer {
                        Text(
                            r.raw,
                            color = AppColors.TextMuted,
                            fontSize = 11.sp,
                            fontFamily = FontFamily.Monospace,
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                }
            }
            else -> LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                if (r.artists.isNotEmpty()) {
                    item { SectionTitle("Artistes") }
                    item {
                        LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                            items(r.artists, key = { it.id }) { a ->
                                Column(
                                    Modifier.width(96.dp).clickable { Previews.artists[a.id] = a; onArtist(a.id) },
                                    horizontalAlignment = Alignment.CenterHorizontally,
                                ) {
                                    Artwork(a.image, 96.dp, round = true)
                                    Spacer(Modifier.height(6.dp))
                                    Text(a.name, color = AppColors.Text, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                                }
                            }
                        }
                    }
                }
                if (r.albums.isNotEmpty()) {
                    item { SectionTitle("Albums") }
                    item {
                        LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            items(r.albums, key = { it.id }) { AlbumCard(it) { onAlbum(it.id) } }
                        }
                    }
                }
                if (r.tracks.isNotEmpty()) {
                    item { SectionTitle("Titres") }
                    itemsIndexed(r.tracks) { i, t ->
                        TrackRow(t, onClick = { player.playQueue(r.tracks, i) }, active = state.current?.id == t.id)
                    }
                }
            }
        }
    }
}
