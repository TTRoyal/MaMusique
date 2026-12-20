import { FlatList } from 'react-native';
import { Stack, useLocalSearchParams } from 'expo-router';
import { getPlaylist } from '../../api/sb';
import { CollectionHeader } from '../../components/CollectionHeader';
import { Screen } from '../../components/Screen';
import { Empty, ErrorView, Loading } from '../../components/States';
import { TrackRow } from '../../components/TrackRow';
import { useAsync } from '../../hooks/useAsync';
import { usePlayer } from '../../player/PlayerContext';

export default function PlaylistScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { playQueue } = usePlayer();
  const { data, error, loading, reload } = useAsync(() => getPlaylist(id), [id]);

  return (
    <Screen>
      <Stack.Screen options={{ title: data?.playlist.name ?? '' }} />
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
              image={data.playlist.image}
              title={data.playlist.name}
              subtitle={`${data.tracks.length} titres`}
              onPlay={data.tracks.length ? () => playQueue(data.tracks, 0) : undefined}
            />
          }
          ListEmptyComponent={<Empty text="Playlist vide." />}
          renderItem={({ item, index }) => <TrackRow track={item} onPress={() => playQueue(data.tracks, index)} />}
        />
      )}
    </Screen>
  );
}
