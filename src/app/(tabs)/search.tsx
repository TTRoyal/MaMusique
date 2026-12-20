import { useEffect, useState } from 'react';
import { Pressable, ScrollView, StyleSheet, Text, TextInput, View } from 'react-native';
import { router } from 'expo-router';
import { search } from '../../api/sb';
import { Artwork } from '../../components/Artwork';
import { Empty, ErrorView, Loading } from '../../components/States';
import { TrackRow } from '../../components/TrackRow';
import { useAsync } from '../../hooks/useAsync';
import { usePlayer } from '../../player/PlayerContext';
import { colors } from '../../theme';

function useDebounced<T>(value: T, ms: number) {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setV(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return v;
}

export default function Search() {
  const [q, setQ] = useState('');
  // Debounce pour respecter la limite de 40 requêtes / 30 s.
  const query = useDebounced(q.trim(), 400);
  const { playQueue } = usePlayer();
  const { data, error, loading, reload } = useAsync(
    () => (query ? search(query) : Promise.resolve(null)),
    [query],
  );

  return (
    <View style={styles.container}>
      <TextInput
        value={q}
        onChangeText={setQ}
        placeholder="Titres, artistes, albums…"
        placeholderTextColor={colors.textMuted}
        style={styles.input}
        autoCorrect={false}
        returnKeyType="search"
      />
      {!query ? (
        <Empty text="Cherche un titre, un artiste ou un album." />
      ) : loading && !data ? (
        <Loading />
      ) : error ? (
        <ErrorView error={error} onRetry={reload} />
      ) : !data || (!data.tracks.length && !data.artists.length && !data.albums.length) ? (
        <Empty text={`Aucun résultat pour « ${query} »`} />
      ) : (
        <ScrollView keyboardShouldPersistTaps="handled">
          {!!data.artists.length && (
            <>
              <Text style={styles.section}>Artistes</Text>
              <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={styles.hList}>
                {data.artists.map((a) => (
                  <Pressable key={a.id} onPress={() => router.push(`/artist/${a.id}`)} style={styles.artist}>
                    <Artwork uri={a.image} size={90} round />
                    <Text style={styles.cardTitle} numberOfLines={1}>
                      {a.name}
                    </Text>
                  </Pressable>
                ))}
              </ScrollView>
            </>
          )}
          {!!data.tracks.length && (
            <>
              <Text style={styles.section}>Titres</Text>
              {data.tracks.map((t, i) => (
                <TrackRow key={t.id} track={t} onPress={() => playQueue(data.tracks, i)} />
              ))}
            </>
          )}
          {!!data.albums.length && (
            <>
              <Text style={styles.section}>Albums</Text>
              <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={styles.hList}>
                {data.albums.map((a) => (
                  <Pressable key={a.id} onPress={() => router.push(`/album/${a.id}`)} style={styles.album}>
                    <Artwork uri={a.image} size={120} />
                    <Text style={styles.cardTitle} numberOfLines={1}>
                      {a.title}
                    </Text>
                    <Text style={styles.cardSub} numberOfLines={1}>
                      {a.artist}
                    </Text>
                  </Pressable>
                ))}
              </ScrollView>
            </>
          )}
          <View style={{ height: 24 }} />
        </ScrollView>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: colors.bg },
  input: {
    backgroundColor: colors.surfaceAlt,
    color: colors.text,
    margin: 16,
    paddingHorizontal: 14,
    paddingVertical: 10,
    borderRadius: 8,
    fontSize: 16,
  },
  section: { color: colors.text, fontSize: 18, fontWeight: '700', paddingHorizontal: 16, marginTop: 12, marginBottom: 8 },
  hList: { paddingHorizontal: 16, gap: 12 },
  artist: { width: 90, alignItems: 'center' },
  album: { width: 120 },
  cardTitle: { color: colors.text, marginTop: 6, fontWeight: '600', fontSize: 13 },
  cardSub: { color: colors.textMuted, fontSize: 12 },
});
