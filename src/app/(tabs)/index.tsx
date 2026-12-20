import { FlatList, Pressable, RefreshControl, ScrollView, StyleSheet, Text, View } from 'react-native';
import { router } from 'expo-router';
import { getMe, getNewReleases, getRecentlyPlayed } from '../../api/sb';
import { Artwork } from '../../components/Artwork';
import { ErrorView, Loading } from '../../components/States';
import { TrackRow } from '../../components/TrackRow';
import { useAsync } from '../../hooks/useAsync';
import { usePlayer } from '../../player/PlayerContext';
import { colors } from '../../theme';

export default function Home() {
  const { playQueue } = usePlayer();
  const { data, error, loading, reload } = useAsync(async () => {
    const [me, releases, recent] = await Promise.all([
      getMe().catch(() => null),
      getNewReleases().catch(() => []),
      getRecentlyPlayed().catch(() => []),
    ]);
    return { me, releases, recent };
  }, []);

  if (loading && !data) return <Loading />;
  if (error) return <ErrorView error={error} onRetry={reload} />;

  return (
    <ScrollView
      style={styles.container}
      refreshControl={<RefreshControl refreshing={loading} onRefresh={reload} tintColor={colors.text} />}
    >
      <Text style={styles.hello}>Salut{data?.me?.name ? ` ${data.me.name}` : ''}</Text>

      {!!data?.releases.length && (
        <>
          <Text style={styles.section}>Nouveautés</Text>
          <FlatList
            horizontal
            data={data.releases}
            keyExtractor={(a) => a.id}
            contentContainerStyle={{ paddingHorizontal: 16, gap: 12 }}
            showsHorizontalScrollIndicator={false}
            renderItem={({ item }) => (
              <Pressable onPress={() => router.push(`/album/${item.id}`)} style={styles.card}>
                <Artwork uri={item.image} size={140} />
                <Text style={styles.cardTitle} numberOfLines={1}>
                  {item.title}
                </Text>
                <Text style={styles.cardSub} numberOfLines={1}>
                  {item.artist}
                </Text>
              </Pressable>
            )}
          />
        </>
      )}

      {!!data?.recent.length && (
        <>
          <Text style={styles.section}>Écouté récemment</Text>
          {data.recent.slice(0, 10).map((t, i, arr) => (
            <TrackRow key={`${t.id}-${i}`} track={t} onPress={() => playQueue(arr, i)} />
          ))}
        </>
      )}
      <View style={{ height: 24 }} />
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: colors.bg },
  hello: { color: colors.text, fontSize: 24, fontWeight: '700', padding: 16 },
  section: { color: colors.text, fontSize: 18, fontWeight: '700', paddingHorizontal: 16, marginTop: 16, marginBottom: 8 },
  card: { width: 140 },
  cardTitle: { color: colors.text, marginTop: 6, fontWeight: '600' },
  cardSub: { color: colors.textMuted, fontSize: 12 },
});
