# Native manual updates

Settings provides stable/prerelease selection, a manual check, authenticated release notes and a link to the centralized Installer Releases page. The channel persists in non-sensitive preferences. Checks run on a blocking worker; the Slint event loop remains responsive. Checks never download, install or execute an application package.

The client pins Installer `8a1e0d2edf6d9dca8561940e2f4d07ae426ba818` with default features disabled and its `updates` feature enabled. Its verifier restricts GitHub authorities, bounds responses, validates semantic versions/channels and engine protocol, and verifies Ed25519 signatures before accepting release metadata. The native notice selects Rust assets matching the running OS/architecture, preserves package signing status and shows checksums. Authenticated metadata does not make an unsigned package OS-signed.

A release operator must authenticate the publisher's 32-byte Ed25519 public key independently, then set the 64-character hexadecimal `YASOMI_UPDATE_PUBLIC_KEY` environment variable **at build time** before `cargo build --locked --release`. Cargo tracks changes to this variable. No key is accepted from a downloaded manifest, preferences or backup. This value is public trust configuration, never a private signing key.

An absent/malformed build-time key disables checks and explicitly displays the unconfigured status. This development build has no production publisher key or live signed update release, so a successful production update is not claimed. The release page remains available for manual review. Installer [update metadata instructions](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Installer/blob/main/docs/UPDATES.md) describe offline signing and package integrity verification.
