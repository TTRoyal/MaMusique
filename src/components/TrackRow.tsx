import { Pressable, StyleSheet, Text, View } from 'react-native';
import { Track } from '../api/sb';
import { usePlayer } from '../player/PlayerContext';
import { colors, formatDuration } from '../theme';
import { Artwork } from './Artwork';

type Props = { track: Track; onPress: () => void; showArtwork?: boolean; position?: number };

export function TrackRow({ track, onPress, showArtwork = true, position }: Props) {
  const { current } = usePlayer();
  const active = current?.id === track.id;
  return (
    <Pressable onPress={onPress} style={({ pressed }) => [styles.row, pressed && styles.pressed]}>
      {position != null && <Text style={styles.position}>{position}</Text>}
      {showArtwork && <Artwork uri={track.thumbnail} size={44} />}
      <View style={styles.info}>
        <Text style={[styles.title, active && styles.active]} numberOfLines={1}>
          {track.title}
        </Text>
        {!!track.artist && (
          <Text style={styles.sub} numberOfLines={1}>
            {track.artist}
          </Text>
        )}
      </View>
      <Text style={styles.sub}>{formatDuration(track.duration)}</Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: 12, paddingHorizontal: 16, paddingVertical: 8 },
  pressed: { backgroundColor: colors.surface },
  position: { color: colors.textMuted, width: 22, textAlign: 'right' },
  info: { flex: 1 },
  title: { color: colors.text, fontSize: 15, fontWeight: '500' },
  active: { color: colors.accent },
  sub: { color: colors.textMuted, fontSize: 13, marginTop: 2 },
});
