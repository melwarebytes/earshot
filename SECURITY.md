# Security Policy

## Reporting a vulnerability

Please report vulnerabilities privately through GitHub Security Advisories:
**Security tab > Report a vulnerability**. Do not open public issues for security problems.

You can expect an acknowledgement within 7 days. Fixes ship in the next release; only the latest release is supported.

## Scope

budbar parses data received over Bluetooth from a paired device, reads a local config file and makes no network connections. Reports about malformed-packet handling (panics, out-of-bounds, resource exhaustion) are especially welcome.
