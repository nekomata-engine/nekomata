# R3D, copied

<https://github.com/Bigfoot71/r3d>, `master` at bb4a7597f20a0d46784b8833241778ccb0f6fe3d (2027-01-02, zlib licence).
No Assimp: glTF goes through the bundled cgltf. Left out: the raylib submodule, `examples/`, `docs/`, `scripts/`
(Python), `cmake/`, and the OBJ and FBX loaders with ufbx.

`raylib/` holds `raylib.h`, `rlgl.h` and `raymath.h` of the raylib commit our sola-raylib fork builds, because
`sola-raylib-sys` doesn't tell a dependent's build script where its headers are.

The commit that adds this folder has R3D's files unchanged, so `git diff <that commit> -- vendor/r3d` is the list
of our changes. `proto3d/build.rs` builds it, without CMake or Python.
