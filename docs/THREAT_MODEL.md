# Threat model (STRIDE)

Assets: the user's PC session, the paired device's settings, the local config file, the distributed executable.

| Surface | Threat | Mitigation |
|---|---|---|
| Bluetooth frames from the device (untrusted input) | **T**ampering / **D**oS: malformed or oversized frames cause panics, overreads or memory growth | Bounded length checks, checksum validation, no `unsafe` in the parser, fuzz/unit tests for every frame type, errors never panic |
| Bluetooth link | **S**poofing: a rogue device impersonates a supported one | Only act on devices the user has already paired in Windows; ignore unknown model identifiers |
| Bluetooth link | **I**nformation disclosure: traffic is sniffed | Out of scope (link security is provided by the OS Bluetooth stack); nothing sensitive is stored or sent |
| Local config file | **T**ampering: another local process edits it to inject odd values | Stored in the per-user profile; parsed with a strict schema; values clamped and validated, unknown keys ignored |
| Config file | **I**nformation disclosure | Holds only UI preferences and device addresses, no credentials |
| Update / distribution of the exe | **T**ampering / **S**poofing: a trojanised binary is distributed | Releases are built in GitHub Actions from tagged commits, published with SHA-256 checksums and build provenance attestations; actions pinned by commit SHA; dependencies checked with cargo-audit and cargo-deny |
| Network | **I**nformation disclosure / **E**levation | The app makes no network connections and has no auto-updater, so there is no remote attack surface |
| Process | **E**levation of privilege | Runs as the normal user, never requests administrator rights |
| Repudiation | Not applicable (single-user local app, no accounts) | - |
