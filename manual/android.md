# Android

`nekomata export --target android` writes `<name>-android.apk`, ready to
install on Android 9 (API 28) or newer. It runs on phones and tablets
(arm64) and on the x86_64 emulator. You don't need the Android SDK or
Java: the runtime comes from the `android` template, fetched and verified
like the others.

- **Package name.** The APK's package name is your game id (see
  [`_config`](game-loop.md#_config) `game_id`). Android wants a reverse-DNS name such as
  `com.yourname.snake`; an id that isn't one is adjusted, and the export
  prints the name it used: characters other than letters, digits and `_`
  become `_`, a part starting with a digit gets an `x` in front, and a part
  that is a Java keyword (`new`, `class`, …) gets a `_` after it. So
  `com.yourname.my-game` and `com.yourname.my_game` end up as the same
  package, and one game installs over the other; give each game its own id.
  Keep it stable: Android treats a new package name as a different app, with
  its own save data.
- **Signing.** The APK is signed with a debug key, which is fine for
  sideloading and itch.io. An update installs over an earlier export only
  when both were signed with the same key; to sign with your own, see
  [Signing Android Exports](#signing-android-exports).
- **Version, orientation and icon.** [`_config`](game-loop.md#_config) sets
  `android_version_code` (raise it for every release you publish),
  `android_version_name` and `orientation` (landscape by default). The
  launcher icon is your `icon` sprite tile, or the nekomata cat. The game
  runs full-screen, with the status and navigation bars hidden.
- **Network access.** The APK asks for Android's `INTERNET` permission only
  when [`_config`](game-loop.md#_config) sets `network = true`, so an offline game asks for
  nothing. Android grants it on install, without a prompt. Your
  [connections](connections.md) stay open while the app is in the background, but the
  game doesn't run there, and Android or the server may drop one meanwhile.
  The game then reads its `close` event when the player returns, and can
  connect again.

**Try it on a device (sideloading).** Either:

- With a USB cable: enable *Developer options* and *USB debugging* on the
  device, then `adb install -r snake-android.apk` (`adb` comes with Android's
  [platform tools](https://developer.android.com/tools/releases/platform-tools)).
  `adb logcat -s nekomata` shows the engine's log and your game's `print` output.
- Without one: copy the APK to the device (download link, cloud drive, USB
  storage), open it from a file manager and allow that app to *install
  unknown apps* when Android asks.

**Publish on itch.io.** Upload the `.apk` as a file of your project and tick
the *Android* platform for it. Players download it in a mobile browser or the
itch app and install it like any sideloaded APK. `butler push` works too:
`butler push snake-android.apk you/snake:android`.

Google Play isn't supported yet: it needs a newer target API and an App
Bundle (`.aab`) instead of an APK.

## Signing Android Exports

Android only installs signed APKs. `nekomata export --target
android` signs with a built-in **debug key** unless you give it your own. The
debug key is fine for sideloading (`adb install`, a download from itch.io) but
it's public, so anyone can sign an APK that installs over yours, and app stores
reject it.

To release-sign, make a PKCS#12 keystore with an RSA key once:

```sh
keytool -genkeypair -keyalg RSA -keysize 4096 -validity 10000 \
  -storetype PKCS12 -alias release -keystore release.p12
```

Then pass it with `--android-keystore`. The password comes from the
`NEKOMATA_ANDROID_KEYSTORE_PASSWORD` environment variable, never a command-line
argument:

```sh
export NEKOMATA_ANDROID_KEYSTORE_PASSWORD='...'
nekomata export --target android --android-keystore release.p12
```

**Keep the same keystore for every update of the game, for as long as it is
published.** Players can't install an update signed with a different key: they
would have to uninstall the game first, and that deletes their save data. If you
lose the keystore or its password, no future version can update the installed
game. Back it up somewhere safe, outside the game's repository, and don't commit
it. Switching from the debug key to a release key also counts as a different
key, so pick your release key before you share the first build you want players
to update.

A keystore made with `openssl pkcs12 -export` works too, as long as the key is
RSA.
