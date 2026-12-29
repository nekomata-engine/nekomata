# 3D prototype (#626)

Throwaway: this branch is never merged. It compares ways to draw 2,000 moving
textured triangles. The scene is `main.lua`, the engine's part `src/proto3d.rs`.

Desktop, from this branch:

    cargo run --release -- run prototype/3d
    cargo run --release --no-default-features --features luajit -- run prototype/3d

Web: `just build-web-release`, then
`cargo run --release -- export prototype/3d --target bundle -o target/web/game.neko`
and `just serve-web`.

Android: `just build-android`, then
`cargo run --release -- export prototype/3d --target android --template-path target/android-template`.

`sheet.py` draws `sprites.png`.
