set -e
cd "$(dirname "$0")"; B=$(ls -d $ANDROID_HOME/build-tools/*|sort -V|tail -1); J=$(ls -d $ANDROID_HOME/platforms/android-3[4-9]*/android.jar|sort -V|tail -1)
mkdir -p o; javac -source 11 -target 11 -cp $J -d o src/test/auto/A.java
$B/d8 --min-api 26 --lib $J --output . $(find o -name '*.class')
$B/aapt2 link -o a.apk --manifest AndroidManifest.xml -I $J
zip -q a.apk classes.dex; $B/zipalign -f 4 a.apk b.apk
P=$(sed -nE 's/.*storePassword = "([^"]*)".*/\1/p' ../../../app/build.gradle.kts)
$B/apksigner sign --ks ../../../app/mamusique.keystore --ks-pass "pass:$P" --out ../../../auto.apk b.apk
