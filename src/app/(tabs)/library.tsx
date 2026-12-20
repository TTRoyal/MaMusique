import { useState } from 'react';
import { FlatList, Pressable, StyleSheet, Text, View } from 'react-native';
import { router } from 'expo-router';
import { getLikedTracks, getMyPlaylists } from '../../api/sb';
import { useAuth } from '../../auth/AuthContext';
import { Artwork } from '../../components/Artwork';
import { Empty, ErrorView, Loading } from '../../components/States';
import { TrackRow } from '../../components/TrackRow';
import { useAsync } from '../../hooks/useAsync';
import { usePlayer } from '../../player/PlayerContext';
import { colors } from '../../theme';

type Tab = 'playlists' | 'liked';

export default function Library() {
  const [tab, setTab] = useState<Tab>('playlists');
  const { logout } = useAuth();

  return (
    <View style={styles.container}>
      <View style={styles.chips}>
        <Chip label="Playlists" active={tab === 'playlists'} onPress={() => setTab('playlists')} />
        <Chip label="Titres likés" active={tab === 'liked'} onPress={() => setTab('liked')} />
        <View style={{ flex: 1 }} />
        <Pressable onPress={logout} hitSlop={8}>
          <Text style={styles.logout}>Déconnexion</Text>
        </Pressable>
      </View>
      {tab === 'playlists' ? <Playlists /> : <Liked />}
    </View>
  );
}

function Chip({ label, active, onPress }: { label: string; active: boolean; onPress: () => void }) {
  return (
    <Pressable onPress={onPress} style={[styles.chip, active && styles.chipActive]}>
      <Text style={[styles.chipText, active && styles.chipTextActive]}>{label}</Text>
    </Pressable>
  );
}

function Playlists() {
  const { data, error, loading, reload } = useAsync(getMyPlaylists, []);
  if (loading && !data) return <Loading />;
  if (error) return <ErrorView error={error} onRetry={reload} />;
  if (!data?.length) return <Empty text="Aucune playlist." />;
  return (
    <FlatList
      data={data}
      keyExtractor={(p) => p.id}
      onRefresh={reload}
      refreshing={loading}
      renderItem={({ item }) => (
        <Pressable onPress={() => router.push(`/playlist/${item.id}`)} style={styles.row}>
          <Artwork uri={item.image} size={56} />
          <View>
            <Text style={styles.title}>{item.name}</Text>
            {item.count != null && <Text style={styles.sub}>{item.count} titres</Text>}
          </View>
        </Pressable>
      )}
    />
  );
}

function Liked() {
  const { playQueue } = usePlayer();
  const { data, error, loading, reload } = useAsync(getLikedTracks, []);
  if (loading && !data) return <Loading />;
  if (error) return <ErrorView error={error} onRetry={reload} />;
  if (!data?.length) return <Empty text="Aucun titre liké." />;
  return (
    <FlatList
      data={data}
      keyExtractor={(t, i) => `${t.id}-${i}`}
      onRefresh={reload}
      refreshing={loading}
      renderItem={({ item, index }) => <TrackRow track={item} onPress={() => playQueue(data, index)} />}
    />
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: colors.bg },
  chips: { flexDirection: 'row', gap: 8, padding: 16, alignItems: 'center' },
  chip: { paddingHorizontal: 14, paddingVertical: 6, borderRadius: 16, backgroundColor: colors.surfaceAlt },
  chipActive: { backgroundColor: colors.accent },
  chipText: { color: colors.text },
  chipTextActive: { color: '#000', fontWeight: '600' },
  logout: { color: colors.textMuted, fontSize: 13 },
  row: { flexDirection: 'row', alignItems: 'center', gap: 12, paddingHorizontal: 16, paddingVertical: 8 },
  title: { color: colors.text, fontSize: 15, fontWeight: '500' },
  sub: { color: colors.textMuted, fontSize: 13, marginTop: 2 },
});
