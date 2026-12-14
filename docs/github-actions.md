# GitHub Actions

## Workflows

### `firmware-ci.yml`
- Triggers: push/PR affecting `firmware/`, manual dispatch
- Installs Python + PlatformIO
- Builds `esp32dev` firmware
- Runs `pio check` (cppcheck/clangtidy) in a non-blocking way for advisory issues
- Uploads firmware binaries (`.bin/.elf/bootloader/partitions`) as artifacts

### `windows-ci.yml`
- Triggers: push/PR affecting `desktop/`, manual dispatch
- Runs on `windows-latest`
- Installs Rust stable + fmt/clippy
- Runs `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`
- Builds release `soilsense-desktop.exe`
- Uploads portable `SoilSense.exe` + SHA256 checksum as artifact

### `security.yml`
- Triggers: push/PR, weekly schedule, manual dispatch
- Runs `cargo audit` for desktop Rust dependencies
- Runs Gitleaks secret scanning
- Minimal permissions

### `release.yml`
- Triggers: tag push `v*` or manual dispatch (with tag input)
- Builds firmware and Windows exe
- Generates `SHA256SUMS.txt`
- Publishes a GitHub Release with artifacts and notes
- Binaries are unsigned (noted in release notes)

## Notes

- Workflows use minimal permissions and concurrency controls.
- Heavy builds run on GitHub-hosted runners (not Codespaces).
- The Windows exe is compiled on a Windows runner (not cross-compiled on Linux).
- For stronger supply-chain hardening, pin actions to commit SHAs (recommended; tag pins are used here for readability in this baseline).

## Artifacts

After a successful run, download artifacts from the Actions run summary:
- `soilsense-firmware-esp32dev` (firmware CI)
- `soilsense-windows-x64` (Windows CI)
