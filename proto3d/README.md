# The 3D prototype (#735), throwaway

Never merged. `game/` is the scene, in Lua over a small `g3d` table. `src/shim.c` holds every call to R3D, `src/lib.rs`
the Rust side of it, `../src/proto3d.rs` the Lua table, and `../vendor/r3d` is R3D.

    cargo run --release --features proto3d -- run proto3d/game            # the scene
    cargo run --release -p nekomata-proto3d --example collide             # collisions, with no window
    proto3d/package.sh <folder>                                           # the Linux zip

It needs what nekomata needs (Rust, a C compiler, and CMake for raylib) and nothing else.
Without `--features proto3d` the build is nekomata as on `main`, and the game runs its 2D part only.

`PROTO3D_RES=1920x1080` sets the resolution, `PROTO3D_KEYS=GV` presses keys at the start, `PROTO3D_QUIT=20` stops after
20 frames and prints the times.
