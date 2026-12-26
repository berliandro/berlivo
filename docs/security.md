# Security and dependency audit

Last updated: 2026-12-26 (0.6.0). Re-run these checks before every release.

## Dependency audit (`cargo audit` 0.23.0)

Command: `cargo audit` (RustSec advisory database loaded 2026-12-26, 1691
advisories; 564 packages in `Cargo.lock`).

Raw result without configuration: **2 vulnerabilities, 11 warnings**.

| Advisory | Crate | Kind | Reaches Windows build? |
| --- | --- | --- | --- |
| RUSTSEC-2026-0194 (7.5) | quick-xml 0.30.0 | duplicate-attribute quadratic time | No — `cargo tree --target x86_64-pc-windows-msvc -i quick-xml@0.30.0` prints nothing; chain is accesskit_unix → atspi → zbus_xml (Linux AT-SPI only) |
| RUSTSEC-2026-0195 (7.5) | quick-xml 0.30.0 | namespace allocation DoS | No — same Linux-only chain |
| RUSTSEC-2024-0429 (unsound) | glib 0.18.5 | `VariantStrIter` unsoundness | No — gtk3 Linux chain only; not in Windows tree |
| RUSTSEC-2026-0543 (unmaintained) | chrono 0.4.46 | unmaintained | Yes (workspace date/time crate); no advisory fix available |
| RUSTSEC-2024-0436 (unmaintained) | paste 1.0.15 | proc-macro no longer maintained | Yes — via accesskit_windows; proc-macro only, no runtime code |
| RUSTSEC-2026-0192 (unmaintained) | ttf-parser 0.25.1 | unmaintained | Yes — via ab_glyph/owned_ttf_parser (font rendering) |
| RUSTSEC-2026-0370/0371/0372, RUSTSEC-2024-0370 | zvariant / zbus_names / zvariant_derive / proc-macro-error | unmaintained | No — Linux-only chains |

`.cargo/audit.toml` ignores only the three advisories that do not exist on the
Windows target (RUSTSEC-2026-0194, RUSTSEC-2026-0195, RUSTSEC-2024-0429), with
the reason inline. With that file `cargo audit` exits 0 and reports
"10 allowed warnings" (all unmaintained/unsound informational entries listed
above). No known vulnerability is compiled into the Windows application.
Open follow-up: egui 0.31.1 pins accesskit_winit 0.23; a future egui upgrade
will drop the old quick-xml/zbus chain even from the lockfile.

`cargo-deny` is not installed on the build machine; licence and advisory
coverage here comes from `cargo audit` + `THIRD_PARTY_NOTICES.md` +
`Cargo.lock`. `scripts/generate-sbom.ps1` produces a minimal **CycloneDX 1.5**
JSON SBOM (281 components) from
`cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc`
so Linux-only optional crates are excluded; CI uploads it as `sbom.cdx.json`
alongside `dist\`. The generated SBOM is a build artifact, not committed.
`docs/ci/workflow.yml` is the CI workflow template (fmt, workspace tests,
clippy `-D warnings`, `cargo audit`, `scripts/release.ps1 -SkipTests` build +
verification gates and SBOM generation on `windows-latest`). The current push
token lacks GitHub's `workflow` scope, so the file is kept under `docs/ci/`
and must be copied to `.github/workflows/ci.yml` with a workflow-scoped token;
it has not run on Actions yet. The interactive `scripts/qa/*.ps1` checks stay
manual because they need a real desktop/tray.

## Code signing

No Authenticode certificate is available in the repository or build store, so
releases are unsigned and SmartScreen may warn. `scripts/release.ps1` supports
`signtool` with `/fd SHA256 /tr <RFC3161> /td SHA256` via
`BERLIVO_SIGN_THUMBPRINT` or `BERLIVO_SIGN_CERT` (+ password) and requires
`Get-AuthenticodeSignature` status `Valid` with a timestamp when signing is
configured (`-RequireSigning`). See `docs/release-checklist.md`.

## Local API token and file permissions

- `local-api.json` is written to `%LOCALAPPDATA%\Berlivo` (or `BERLIVO_HOME`)
  with a 256-bit random bearer token, the loopback port, PID and version. The
  server binds `127.0.0.1:0` only.
- ACL checked with `icacls` on this machine: `SYSTEM:(I)(F)`,
  `BUILTIN\Administrators:(I)(F)`, `DESKTOP-AT-8ER\nberl:(I)(F)` — inherited
  from the per-user profile, identical to `secrets.dat`; no `Users`/`Everyone`
  ACE. Other local users cannot read it under normal Windows profile ACLs.
  Any process running as the same signed-in user can read it (inherent to a
  per-user CLI token; that process could also drive the UI directly).
- The token is never written to logs, settings or the support bundle.
  `local-api.json` is removed on app exit and before the shutdown reply where
  applicable. Requests without `Authorization: Bearer <token>` receive HTTP 401.
- The bearer check compares bytes in constant time (`api.rs::constant_time_eq`,
  unit-tested for equal, differing, and different-length inputs) so token
  mismatches do not leak timing information.

## Logs and diagnostics

- `process.log` and `berlivo.ndjson` pass through
  `berlivo_core::diagnostics::redact_secrets` (provider/GitHub/Slack key
  prefixes, `Bearer` tokens, `api_key`/`token`/`secret`/`password` fields) and
  rotate at 1 MiB keeping `.1` and `.2`. Unit tests cover every supported
  credential shape (all `gsk_`/`xai-`/`sk-`/`AIza`/`gh[pousr]_`/
  `github_pat_`/`xox[abprs]-` prefixes, `Bearer` variants including
  base64/punctuation, `api_key`/`apiKey`/`access_token`/`refresh_token`/
  `id_token`/`token`/`secret`/`password`/`authorization` fields, multiple
  secrets on one line) and confirm ordinary prose is left untouched. The
  redactor targets bearer tokens and provider keys; `Authorization: Basic`/
  `Digest` values are not redacted, but Berlivo only ever sends `Bearer`
  headers and never logs request headers.
- Panic reports write redacted `crash.txt`, `process.log` and a local minidump
  `crash-<timestamp>.dmp` (`MiniDumpWriteDump`, normal + data segments).
  **Note:** a minidump is a memory snapshot of the process and can contain
  in-memory data; treat it as sensitive when sharing a support bundle.
- About → Diagnostics "Copy diagnostics"/"Save support bundle" builds a text
  report from version, OS, paths, log metadata, state summary and redacted
  activity; it never reads `secrets.dat` or `local-api.json`.

## Updater

- HTTPS via reqwest with `rustls-tls` (no native OpenSSL/native-tls).
- Every downloaded asset must match a 64-hex SHA-256 from the GitHub API
  asset `digest` or `SHA256SUMS.txt`; releases without a checksum are refused.
- `validate_pe` requires `MZ` + `PE\0\0` + PE32/PE32+ optional header and
  checks the PE subsystem: `berlivo-app.exe` must be 2 (GUI) and `berlivo.exe`
  must be 3 (console) before staging succeeds. A mismatch rolls back the staged
  directory. Tests: `updates_http.rs`, `updates_resilience.rs`,
  `validate_pe_rejects_non_pe_files_and_wrong_subsystems`.
- Transient HTTP failures are retried with bounded backoff; failed staging
  removes the version directory; stale `v*` directories and `*.download` temps
  are swept. Cached check results are plain release metadata under
  `%LOCALAPPDATA%\Berlivo\updates\check-cache.json` (no credentials).
- The swap is rename-old → copy-new inside the per-user install directory;
  backups are removed with retries, the helper's own renamed image is deleted
  by a delayed hidden `cmd`, and the installer sweeps leftovers on the next run.
