import { Pressable, StyleSheet, Text, View } from 'react-native';
import { colors } from '../theme';
import { Artwork } from './Artwork';

type Props = {
  image?: string;
  title: string;
  subtitle?: string;
  round?: boolean;
  onPlay?: () => void;
};

export function CollectionHeader({ image, title, subtitle, round, onPlay }: Props) {
  return (
    <View style={styles.wrap}>
      <Artwork uri={image} size={200} round={round} />
      <Text style={styles.title}>{title}</Text>
      {!!subtitle && <Text style={styles.sub}>{subtitle}</Text>}
      {onPlay && (
        <Pressable onPress={onPlay} style={styles.play}>
          <Text style={styles.playText}>▶  Lecture</Text>
        </Pressable>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { alignItems: 'center', padding: 16, gap: 6 },
  title: { color: colors.text, fontSize: 22, fontWeight: '800', marginTop: 12, textAlign: 'center' },
  sub: { color: colors.textMuted },
  play: { backgroundColor: colors.accent, paddingHorizontal: 28, paddingVertical: 10, borderRadius: 24, marginTop: 10 },
  playText: { color: '#000', fontWeight: '700' },
});
