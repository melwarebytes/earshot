# Threat model (STRIDE)

Assets: the user's PC session, the paired device's settings, the local debug log, the distributed executable.

| Surface | Threat | Mitigation |
|---|---|---|
| Bluetooth frames from the device (untrusted input) | **T**ampering / **D**oS: malformed or oversized frames cause panics, overreads or memory growth | Bounded length checks, checksum validation, no `unsafe` in the parser, fuzz/unit tests for every frame type, errors never panic |
| Bluetooth link | **S**poofing: a rogue device impersonates a supported one | Only devices already paired in Windows are used, but any paired device advertising the vendor RFCOMM service UUID is trusted as a supported one. Spoofing therefore requires the user to pair the rogue device first. The parser is panic-free and length-bounded, so a hostile peer can at worst show wrong state |
| Bluetooth link | **I**nformation disclosure: traffic is sniffed | Out of scope (link security is provided by the OS Bluetooth stack); nothing sensitive is stored or sent |
| Debug log (`%LOCALAPPDATA%\earshot\earshot-debug.log`) | **I**nformation disclosure | Opt-in only (`--debug` or `EARSHOT_DEBUG`), capped at 1 MB, restarted each run. It contains raw TX/RX frames and the Bluetooth device's friendly name, so review it before sharing |
| System fonts | **T**ampering | The UI reads fonts from `%WINDIR%\Fonts` at runtime (read-only); nothing is written there |
| Update / distribution of the exe | **T**ampering / **S**poofing: a trojanised binary is distributed | Releases are built in GitHub Actions from tagged commits, published with SHA-256 checksums and build provenance attestations; actions pinned by commit SHA; dependencies checked with cargo-audit and cargo-deny |
| Network | **I**nformation disclosure / **E**levation | The app makes no network connections and has no auto-updater, so there is no remote attack surface |
| Process | **E**levation of privilege | Runs as the normal user, never requests administrator rights |
| Repudiation | Not applicable (single-user local app, no accounts) | - |
