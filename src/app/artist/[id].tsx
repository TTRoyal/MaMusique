import { Pressable, ScrollView, StyleSheet, Text } from 'react-native';
import { Stack, router, useLocalSearchParams } from 'expo-router';
import { getArtist } from '../../api/sb';
import { Artwork } from '../../components/Artwork';
import { CollectionHeader } from '../../components/CollectionHeader';
import { Screen } from '../../components/Screen';
import { ErrorView, Loading } from '../../components/States';
import { TrackRow } from '../../components/TrackRow';
import { useAsync } from '../../hooks/useAsync';
import { usePlayer } from '../../player/PlayerContext';
import { colors } from '../../theme';

export default function ArtistScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { playQueue } = usePlayer();
  const { data, error, loading, reload } = useAsync(() => getArtist(id), [id]);

  return (
    <Screen>
      <Stack.Screen options={{ title: data?.artist.name ?? '' }} />
      {loading && !data ? (
        <Loading />
      ) : error || !data ? (
        <ErrorView error={error} onRetry={reload} />
      ) : (
        <ScrollView>
          <CollectionHeader
            image={data.artist.image}
            title={data.artist.name}
            round
            onPlay={data.topTracks.length ? () => playQueue(data.topTracks, 0) : undefined}
          />
          {!!data.topTracks.length && <Text style={styles.section}>Populaires</Text>}
          {data.topTracks.slice(0, 10).map((t, i) => (
            <TrackRow key={t.id} track={t} position={i + 1} onPress={() => playQueue(data.topTracks, i)} />
          ))}
          {!!data.albums.length && <Text style={styles.section}>Albums</Text>}
          <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={styles.hList}>
            {data.albums.map((a) => (
              <Pressable key={a.id} onPress={() => router.push(`/album/${a.id}`)} style={{ width: 130 }}>
                <Artwork uri={a.image} size={130} />
                <Text style={styles.cardTitle} numberOfLines={1}>
                  {a.title}
                </Text>
              </Pressable>
            ))}
          </ScrollView>
        </ScrollView>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  section: { color: colors.text, fontSize: 18, fontWeight: '700', paddingHorizontal: 16, marginTop: 16, marginBottom: 8 },
  hList: { paddingHorizontal: 16, gap: 12, paddingBottom: 24 },
  cardTitle: { color: colors.text, marginTop: 6, fontWeight: '600', fontSize: 13 },
});
