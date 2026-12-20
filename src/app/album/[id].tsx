import { FlatList } from 'react-native';
import { Stack, useLocalSearchParams } from 'expo-router';
import { getAlbum } from '../../api/sb';
import { CollectionHeader } from '../../components/CollectionHeader';
import { Screen } from '../../components/Screen';
import { ErrorView, Loading } from '../../components/States';
import { TrackRow } from '../../components/TrackRow';
import { useAsync } from '../../hooks/useAsync';
import { usePlayer } from '../../player/PlayerContext';

export default function AlbumScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { playQueue } = usePlayer();
  const { data, error, loading, reload } = useAsync(() => getAlbum(id), [id]);

  return (
    <Screen>
      <Stack.Screen options={{ title: data?.album.title ?? '' }} />
      {loading && !data ? (
        <Loading />
      ) : error || !data ? (
        <ErrorView error={error} onRetry={reload} />
      ) : (
        <FlatList
          data={data.tracks}
          keyExtractor={(t, i) => `${t.id}-${i}`}
          ListHeaderComponent={
            <CollectionHeader
              image={data.album.image}
              title={data.album.title}
              subtitle={data.album.artist}
              onPlay={data.tracks.length ? () => playQueue(data.tracks, 0) : undefined}
            />
          }
          renderItem={({ item, index }) => (
            <TrackRow
              track={item}
              showArtwork={false}
              position={index + 1}
              onPress={() => playQueue(data.tracks, index)}
            />
          )}
        />
      )}
    </Screen>
  );
}
