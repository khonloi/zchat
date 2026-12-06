# ADR 0004: Windows Data Directory Migration & Crypto Hardening

- **Status:** Accepted
- **Date:** 2026-12-06

## Context

1. On Windows, `data_dir::resolve` previously returned `cwd` (`Platform::Other`). System-wide installations under `C:\Program Files\ctdozlite` with `WorkingDir: "{app}"` caused startup failures when standard users lacked write permission to `cwd`.
2. `rsa = "0.9.10"` carries advisory `RUSTSEC-2023-0071` (Marvin Attack timing side-channel on PKCS#1 v1.5 decryption). Zalo's Sync V1 mobile backup key exchange mandates RSA PKCS#1 v1.5.

## Decisions

1. **Windows `%LOCALAPPDATA%\ctdozlite` (`src/data_dir.rs`):**
   - Added `Platform::Windows { local_app_data: Option<&Path> }`, resolving `<LOCALAPPDATA>\ctdozlite` by default (falling back to `cwd` only if `LOCALAPPDATA` is unset or `--data-dir` is explicitly provided).
   - On initialization without `--data-dir`, legacy data in `cwd` or the executable's directory is atomically copied into `<LOCALAPPDATA>\ctdozlite` via `migrate_legacy_data` (preserving the original copy).
2. **`rsa` (`RUSTSEC-2023-0071`) Mitigation Posture:**
   - Retained `rsa` strictly for local single-shot Sync V1 key unwrapping (`src/history_sync.rs`), where no decryption oracle is exposed over the network.
   - Added `zeroize` and `subtle` for key material cleanup and constant-time comparisons, replaced time-seeded PRNGs with `getrandom::fill`, and raised new `app_lock` PBKDF2 defaults to `600_000` iterations.
