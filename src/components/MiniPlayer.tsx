import { Pressable, StyleSheet, Text, View } from 'react-native';
import { router } from 'expo-router';
import { useAudioPlayerStatus } from 'expo-audio';
import { usePlayer } from '../player/PlayerContext';
import { colors } from '../theme';
import { Artwork } from './Artwork';

export function MiniPlayer() {
  const { current, player, toggle, next } = usePlayer();
  const status = useAudioPlayerStatus(player);
  if (!current) return null;
  const progress = status.duration > 0 ? status.currentTime / status.duration : 0;

  return (
    <Pressable onPress={() => router.push('/player')} style={styles.wrap}>
      <View style={styles.row}>
        <Artwork uri={current.thumbnail} size={40} />
        <View style={styles.info}>
          <Text style={styles.title} numberOfLines={1}>
            {current.title}
          </Text>
          <Text style={styles.sub} numberOfLines={1}>
            {current.artist}
          </Text>
        </View>
        <Pressable onPress={toggle} hitSlop={12} style={styles.btn}>
          <Text style={styles.btnText}>{status.playing ? '❚❚' : '▶'}</Text>
        </Pressable>
        <Pressable onPress={next} hitSlop={12} style={styles.btn}>
          <Text style={styles.btnText}>⏭</Text>
        </Pressable>
      </View>
      <View style={styles.track}>
        <View style={[styles.fill, { width: `${progress * 100}%` }]} />
      </View>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  wrap: { backgroundColor: colors.surfaceAlt, marginHorizontal: 8, marginBottom: 6, borderRadius: 8, overflow: 'hidden' },
  row: { flexDirection: 'row', alignItems: 'center', gap: 10, padding: 8 },
  info: { flex: 1 },
  title: { color: colors.text, fontWeight: '600' },
  sub: { color: colors.textMuted, fontSize: 12 },
  btn: { paddingHorizontal: 8 },
  btnText: { color: colors.text, fontSize: 18 },
  track: { height: 2, backgroundColor: '#444' },
  fill: { height: 2, backgroundColor: colors.text },
});
