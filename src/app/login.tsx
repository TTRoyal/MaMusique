import { ActivityIndicator, Pressable, StyleSheet, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';
import { useAuth } from '../auth/AuthContext';
import { colors } from '../theme';

export default function Login() {
  const { login, loggingIn, error, redirectUri } = useAuth();

  return (
    <SafeAreaView style={styles.container}>
      <View style={styles.center}>
        <Text style={styles.logo}>MaMusique</Text>
        <Text style={styles.subtitle}>Connecte ton compte SB'Music pour commencer.</Text>
        <Pressable onPress={login} disabled={loggingIn} style={styles.button}>
          {loggingIn ? (
            <ActivityIndicator color="#000" />
          ) : (
            <Text style={styles.buttonText}>Se connecter avec SB'Music</Text>
          )}
        </Pressable>
        {!!error && <Text style={styles.error}>{error}</Text>}
      </View>
      <Text style={styles.hint} selectable>
        Redirect URI à déclarer sur dev.sb-music.com :{'\n'}
        {redirectUri}
      </Text>
    </SafeAreaView>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: colors.bg, padding: 24 },
  center: { flex: 1, justifyContent: 'center', alignItems: 'center', gap: 16 },
  logo: { color: colors.text, fontSize: 36, fontWeight: '800' },
  subtitle: { color: colors.textMuted, textAlign: 'center' },
  button: {
    backgroundColor: colors.accent,
    paddingVertical: 14,
    paddingHorizontal: 28,
    borderRadius: 30,
    marginTop: 12,
    minWidth: 240,
    alignItems: 'center',
  },
  buttonText: { color: '#000', fontWeight: '700', fontSize: 16 },
  error: { color: colors.danger, textAlign: 'center' },
  hint: { color: colors.textMuted, fontSize: 11, textAlign: 'center' },
});
