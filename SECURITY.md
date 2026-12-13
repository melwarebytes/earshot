# Security Policy

## Reporting a vulnerability

Please report vulnerabilities privately through GitHub Security Advisories:
**Security tab > Report a vulnerability**. Do not open public issues for security problems.

You can expect an acknowledgement within 7 days. Fixes ship in the next release; only the latest release is supported.

## Scope

Earshot parses data received over Bluetooth from a paired device, makes no network connections and has no config file. It reads system fonts from `%WINDIR%\Fonts` (read-only) and, only when run with `--debug` or `EARSHOT_DEBUG`, writes a capped (1 MB) log to `%LOCALAPPDATA%\earshot\earshot-debug.log` containing raw frames and the device's friendly name. Any paired device advertising the vendor RFCOMM service UUID is trusted; spoofing one requires pairing it first. Reports about malformed-packet handling (panics, out-of-bounds, resource exhaustion) are especially welcome.
