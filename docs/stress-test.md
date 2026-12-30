# Stress test results

The **stress test** (`examples/stress_test/`) finds, scene by scene, how much
work a game can do on a machine before it stops averaging 60 frames per second.
This file says how to run it and what its results mean, and keeps the results of
real machines.

It is a measuring tool. It **doesn't block a release**: run it when you want to
compare two versions, two Lua VMs or two platforms.

## Running it

A full run takes about 10 minutes at most and needs no input. Before it:

- use a release build, as every command here does. The results of dev mode say
  "dev mode": don't keep them;
- close other programs, and plug a laptop or phone in, with battery saving off;
- go fullscreen, because a shader costs more the more pixels it covers;
- leave the game in front until the results show: in the background it is paused.

Pick "All scenes" on the start screen, or one scene. While it runs, "Skip" goes
on to the next scene and "End" shows the results so far. The results are plain
text, the same on the screen and in the log.

### Desktop

```sh
just stress-test          # Lua 5.5
just stress-test luajit   # LuaJIT
```

It starts in fullscreen. The results are in the terminal too.

### Web

```sh
just package-web-zip stress_test
just serve-web
```

1. Open <http://localhost:3535>, or port 3535 of the computer's address from a
   phone on the same network. "Click to play" starts the game.
2. Use the Fullscreen button on the start screen, by tap, click or key: a
   browser refuses it to a gamepad. Check that the page really covers the
   screen, and stay in fullscreen until the results show.
3. Copy the results from the browser's console, or photograph the screen.

On the web `neko.is_fullscreen()` can be wrong: the game isn't told when Esc
leaves fullscreen or when the browser refuses it. So results without "not in
fullscreen" don't prove that the run was in fullscreen. If you aren't sure, run
it again.

### Android

This needs the NDK and the Android SDK (`DEVELOPING.md` → "Android Build
Notes").

```sh
just build-android
cargo run -- export examples/stress_test --target android \
    --template-path target/android-template
adb install -r stress_test-android.apk
adb logcat -s nekomata
```

Start "Stress test" on the phone and tap "All scenes". It always covers the
screen. The results fit on one screen, to photograph, and are in the log.

The library in the APK is the release build, whatever builds the export command.
An emulator says nothing about a phone's speed: use a real one.

## What the results mean

A scene holds a load for 3 seconds and ignores the first. The load passes when
the frames of the other two average at most 16.75 ms. It then grows by half; one
that fails is tried once more. After the first load that fails twice, the scene
goes back to the last one that passed and grows by 5% of it, until a load fails
twice again. If it gets as far as the load that failed and passes there, that
failure was a passing one, and it grows by half again.

- **Limit**: the number in a scene's line, the last load that passed. The next
  one up, about 5% more, was too much, so a difference of 5% between two runs
  means nothing. What one unit of load is, is at the top of each scene's file in
  `examples/stress_test/scenes/`.
- **The time after it** is the average frame time at the limit. It is near 16.67
  ms however fast the machine is, since a game waits for the display. Compare
  the limits, not the times.
- **"under"**: even the starting load was too much. The limit is somewhere below
  that number.
- **"reached its cap"**: the load got to the most there is and still passed. The
  number is the engine's or the scene's cap, not the machine's limit. The voices
  scene ends this way on a machine that mixes all the voices the engine plays.
  On one that can't, the engine drops some, and the limit is the last load whose
  voices all kept sounding.
- **The display warning**, "this display or browser doesn't hold 60 fps": the
  game was too slow with nothing but the readout on the screen, on a second try
  too. Every limit after it is meaningless. Look for a display set below 60 Hz, battery saving or a
  browser without its graphics card, and run it again. Don't keep these results.
- **The fullscreen warning**, "fullscreen was left during the run": the run
  began in fullscreen and wasn't in it all the time, even if it went back. A
  smaller window has fewer pixels for a shader, so the limits of the shader and
  mixed scenes can be too high. Don't keep these results. On the web it can be
  missing, as "not in fullscreen" can, and on Android it never shows.
- **"skipped"** and **"Ended during"**: you stopped that scene, so it has no
  limit.

## Results

**Compare only results from the same machine**, on the same platform and at the
same screen resolution. Two machines differ in too much for their numbers to say
anything about the engine.

Add one row per run, newest last, and only from a real machine: never from a
cloud container, a virtual machine or an emulator.

- **Engine version**: as the results' first line has it. For a `-dev` version,
  add the commit.
- **Platform**: as in the results, with the browser and its version for the web.
- **Machine**: model, processor, graphics card and operating system.
- **Screen**: its resolution in real pixels, and its refresh rate. "Virtual" is a
  screen that only the compositor has: the graphics card draws it, but no monitor
  shows it. A browser doesn't hold 60 fps on one, so run it on a real screen.
- **Scenes**: the limit alone, as "under N" or "N (cap)" where the results say
  so, and "–" for a scene that wasn't run or was skipped.

| Date | Engine version | Platform | Lua VM | Machine | Screen | Sprites | Shapes | Triangles | Text | Lua work | Memory churn | Voices | Shader | Mixed |
| ---- | -------------- | -------- | ------ | ------- | ------ | ------- | ------ | --------- | ---- | -------- | ------------ | ------ | ------ | ----- |
| 2026-12-30 | 4.4.0-dev (a217ae2) | android | lua55 | Samsung Galaxy S23 (SM-S911B), Android 17 | 2340x1080, 120 Hz | 49705 | 11524 | 14980 | 2934 | 149179 | 31695 | 94 | 4820 | 4593 |
| 2026-12-30 | 4.4.0-dev (a217ae2) | linux | lua55 | Laptop, AMD Ryzen AI 9 HX 370, Radeon 890M, Omarchy (Linux 7.3.10, Mesa 26.3.1) | 1920x1080, 120 Hz (virtual) | 71315 | 28521 | 27225 | 4593 | 214039 | 51866 | 128 (cap) | 2638 | 8614 |
| 2026-12-31 | 4.4.0-dev (a217ae2) | linux | luajit | Laptop, AMD Ryzen AI 9 HX 370, Radeon 890M, Omarchy (Linux 7.3.10, Mesa 26.3.1) | 1920x1080, 120 Hz (virtual) | 58349 | 35001 | 56389 | 4784 | 2216391 | 9390 | 128 (cap) | 2638 | 11624 |
| 2026-12-31 | 4.4.0-dev (a217ae2) | web, Chrome 159 | lua55 | Laptop, AMD Ryzen AI 9 HX 370, Radeon 890M, Omarchy (Linux 7.3.10, Mesa 26.3.1) | 1920x1080, 120 Hz | 56188 | 22470 | 23334 | 4211 | 168637 | 45383 | 102 | 2524 | 7178 |
