# Android

Nekomata exports a game as an APK, the file that installs an app on Android. It runs on
phones and tablets (arm64) with Android 9 (API 28) or newer and OpenGL ES 3.0, and on the
x86_64 emulator.
You don't need the Android SDK or Java.

1. Give the game a `game_id` in [`_config`](game-loop.md#_config), such as
   `com.yourname.snake`. If it's played with the keyboard, add
   [touch buttons](game-loop.md#touch-buttons-and-sticks).
2. Run `nekomata export --target android`. It writes `<name>-android.apk`. The first time,
   it downloads the Android [template](export.md#cross-platform-templates).
3. [Try it on a device](#trying-it-on-a-device).
4. Before you share it, [make a key of your own](#signing-android-exports), and use it for
   every version.
5. [Publish it](#publishing).

## What `_config` sets

- **Package name.** This is your `game_id`. Android tells apps apart by it, so keep it
  the same: a new one is a different app, with its own save data. Android wants a
  reverse-DNS name, so the export changes an id that isn't one, and prints the name it
  used:
  - Characters other than letters, digits and `_` become `_`.
  - A part that doesn't start with a letter gets an `x` in front.
  - A part that is a Java keyword (`new`, `class`, …) gets a `_` after it.

  So `com.yourname.my-game` and `com.yourname.my_game` end up as the same package, and one
  game installs over the other. Give each game its own id.
- **Version.** Raise `android_version_code` for every release you publish.
  `android_version_name` is the version players see.
- **Orientation.** `orientation` is landscape unless you set it. The game runs
  full-screen, with the status and navigation bars hidden.
- **Icon.** The launcher icon is your `icon` sprite, or the nekomata cat.
- **Network access.** The APK asks for Android's `INTERNET` permission only with
  `network = true`, so an offline game asks for nothing. Android grants it on install,
  without asking the player.

While the app is in the background, the game doesn't run. Its
[connections](connections.md) stay open, but Android or the server may close one
meanwhile. The game then reads its `close` event when the player returns, and can connect
again.

## Trying it on a device

With a USB cable:

1. Turn on *Developer options* and *USB debugging* on the device.
2. Run `adb install -r snake-android.apk`. `adb` comes with Android's
   [platform tools](https://developer.android.com/tools/releases/platform-tools).
3. `adb logcat -s nekomata` shows the engine's log and what your game prints.

Without a cable, copy the APK to the device (a download link, cloud drive or USB storage),
open it in a file manager, and allow that app to *install unknown apps* when Android asks.

## Signing Android Exports

Android only installs signed APKs, and installs an update only when it was signed with the
same key as the version before.

Without a key of yours, `nekomata export` signs with a built-in **debug key**. It is fine
for trying the game and for itch.io. But it's public, so anyone can sign an APK that
installs over yours, and app stores refuse it.

To sign with your own key:

1. Make a PKCS#12 keystore with an RSA key, once:

   ```sh
   keytool -genkeypair -keyalg RSA -keysize 4096 -validity 10000 \
     -storetype PKCS12 -alias release -keystore release.p12
   ```

   `keytool` comes with Java. A keystore made with `openssl pkcs12 -export` works too, as
   long as the key is RSA.
2. Export with it. The password comes from an environment variable, never from the
   command line:

   ```sh
   export NEKOMATA_ANDROID_KEYSTORE_PASSWORD='...'
   nekomata export --target android --android-keystore release.p12
   ```

**Keep the same keystore for every update of the game, for as long as it is published.**
Players can't install an update signed with another key. They would have to uninstall the
game first, and that deletes their save data. If you lose the keystore or its password, no
later version can update the installed game. Keep a copy somewhere safe, outside the game's
repository, and don't commit it.

Going from the debug key to your own is a change of key too. So pick your key before you
share the first build that you want players to update.

## Publishing

**On itch.io**, upload the `.apk` as a file of your project and tick the *Android* platform
for it. Players download it in a mobile browser or the itch app, and install it as above.
`butler push` works too: `butler push snake-android.apk you/snake:android`.

**Google Play** isn't supported yet. It needs a newer target API, and an App Bundle
(`.aab`) instead of an APK.
