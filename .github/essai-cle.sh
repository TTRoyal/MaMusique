set -x
P=com.ttroyal.mamusique
adb install old.apk || exit 1
adb shell am start -W -n $P/.MainActivity; sleep 5
adb shell run-as $P true 2>/dev/null
first=$(adb shell dumpsys package $P | grep firstInstallTime)
adb install -r new.apk || { echo "ECHEC mise à jour"; exit 1; }
[ "$first" = "$(adb shell dumpsys package $P | grep firstInstallTime)" ] || { echo "ECHEC réinstallée"; exit 1; }
adb logcat -c; adb shell am start -W -n $P/.MainActivity; sleep 6
adb shell pidof $P || { adb logcat -d | grep -A15 AndroidRuntime; echo "ECHEC lancement"; exit 1; }
adb install -r new.apk || { echo "ECHEC mise à jour suivante"; exit 1; }
if adb install -r fake.apk; then echo "ECHEC ancienne clé acceptée"; exit 1; fi
echo "ESSAI REUSSI"
