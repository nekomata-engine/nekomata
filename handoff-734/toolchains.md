# Toolchains (ticket 738 installed them, one copy for all agents)

Source this before any web or Android build:

```sh
source /opt/emsdk/emsdk_env.sh >/dev/null 2>&1      # emcc 5.0.6, for `just build-web-release`
export ANDROID_HOME=/opt/android-sdk ANDROID_SDK_ROOT=/opt/android-sdk
export ANDROID_NDK_HOME=/opt/android-sdk/ndk/27.3.13750724   # r27d
export PATH=$PATH:/opt/android-sdk/platform-tools
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2
```

- Emscripten: /opt/emsdk, by `EMSDK_DIR=/opt/emsdk scripts/setup_emscripten.sh`.
- Android: NDK r27d, platforms/android-34 (platform-34-ext7_r03), platform-tools (adb).
- Rust targets: wasm32-unknown-emscripten, aarch64-linux-android, x86_64-linux-android.
- OpenGL ES 3 on the web and Android (ticket 738) needs commits of our forks that aren't pushed yet. Until they are, build
  web and Android with `PATH=/tmp/738bin:$PATH`: its `cargo` takes sola-raylib from /home/user/sola-raylib (branch
  `claude/project-thread-mvczua`). It changes Cargo.lock: put that back with `git checkout Cargo.lock` before a commit.
- ES 3 on Android links libGLESv3, not libGLESv2. Emscripten wants `-sMIN_WEBGL_VERSION=2 -sMAX_WEBGL_VERSION=2` for WebGL 2.
- A fragment shader of `#version 100` doesn't link with raylib's default vertex shader on ES 3 (`#version 300 es`): see
  `vertex_shader_for` in src/shader.rs.
