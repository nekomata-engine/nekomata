# Vendored crates

## `apk` 0.4.0 and `xcommon` 0.3.0

The APK writer behind `nekomata export --target android`. Copied from the
crates.io releases (upstream: [rust-mobile/xbuild](https://github.com/rust-mobile/xbuild),
commit `dc0c3d9`, licensed `Apache-2.0 OR MIT`) and kept here because 0.4.0 is
the latest release and pins `zip` 0.6 and `rsa` 0.7, both with open
advisories, while upstream has been quiet since Aug 2025.

Changes from the published sources:

- `zip` 0.6 → 9 (the engine's own version). Entries get their alignment from
  `SimpleFileOptions::with_alignment` instead of the removed
  `start_file_aligned`, and a fixed DOS-epoch timestamp so exports stay
  reproducible. `ZipFile` is generic over its reader.
- `rsa` 0.7 → 0.10 and `sha2` 0.10 → 0.11. Signing and verification use
  `Pkcs1v15Sign` (`PaddingScheme` is gone); `RsaPrivateKey`/`RsaPublicKey` are
  now `PrivateKey`/`PublicKey`.
- An integer attribute may be written in hexadecimal, as the crate itself
  writes `android:glEsVersion`. It failed to compile the manifest before.
- Small lint fixes so the crates build warning-free on the current toolchain.

They are path dependencies of the engine, not workspace members, so their own
tests don't run under `cargo test`; the export tests in
`src/android_export.rs` cover what the engine uses.
