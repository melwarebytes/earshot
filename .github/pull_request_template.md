## Summary

## Security checklist

- [ ] No secrets, tokens or personal data added
- [ ] No vendor code, assets or branding copied (clean-room only)
- [ ] Untrusted input (Bluetooth frames, config) is validated and cannot panic
- [ ] No new network access or elevated privileges
- [ ] New dependencies reviewed (`cargo deny check`, `cargo audit`)
- [ ] Tests added or updated
