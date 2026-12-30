#!/usr/bin/env bash
set -euo pipefail

# Idempotent GridMat environment bootstrap script invoked by .agents/environment.json.

sed -i '/case \$- in/,/esac/d' "${HOME}/.bashrc" 2>/dev/null || true
grep -qxF 'export PATH="/opt/cargo/bin:$HOME/.local/bin:$PATH"' "${HOME}/.bashrc" 2>/dev/null \
  || echo 'export PATH="/opt/cargo/bin:$HOME/.local/bin:$PATH"' >> "${HOME}/.bashrc"
export PATH="/opt/cargo/bin:${HOME}/.local/bin:${PATH}"

CARGO_BIN_DIR="${CARGO_HOME:-/opt/cargo}/bin"
mkdir -p "${CARGO_BIN_DIR}"

# 1. System dev headers & QA utilities (skip apt-get if already installed)
PKGS=(
  pkg-config libgtk-3-dev libayatana-appindicator3-dev libxdo-dev
  libxrandr-dev libx11-dev libwayland-dev libxkbcommon-dev
  libgl1-mesa-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
  libdbus-1-dev fonts-jetbrains-mono python3-pil jq zip unzip
)
MISSING=()
for p in "${PKGS[@]}"; do
  if ! dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'install ok installed'; then
    MISSING+=("$p")
  fi
done
if [ "${#MISSING[@]}" -gt 0 ]; then
  if command -v sudo >/dev/null 2>&1; then
    sudo DEBIAN_FRONTEND=noninteractive apt-get update -qq
    sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq "${MISSING[@]}"
  else
    DEBIAN_FRONTEND=noninteractive apt-get update -qq
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq "${MISSING[@]}"
  fi
fi

# 2. Rust security & SBOM CLI binaries (installed only if missing or wrong version)
TMPDIR="$(mktemp -d)"
trap 'rm -rf "${TMPDIR}"' EXIT

if ! "${CARGO_BIN_DIR}/cargo-deny" --version 2>/dev/null | grep -q '0.22.3'; then
  curl -fsSL -o "${TMPDIR}/cargo-deny.tar.gz" \
    "https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/cargo-deny-0.22.3-x86_64-unknown-linux-musl.tar.gz"
  curl -fsSL -o "${TMPDIR}/cargo-deny.sha256" \
    "https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/cargo-deny-0.22.3-x86_64-unknown-linux-musl.tar.gz.sha256"
  test "$(awk '{print $1}' "${TMPDIR}/cargo-deny.sha256")" = "$(sha256sum "${TMPDIR}/cargo-deny.tar.gz" | awk '{print $1}')"
  tar -xzf "${TMPDIR}/cargo-deny.tar.gz" -C "${TMPDIR}"
  cp "${TMPDIR}/cargo-deny-0.22.3-x86_64-unknown-linux-musl/cargo-deny" "${CARGO_BIN_DIR}/cargo-deny"
  chmod +x "${CARGO_BIN_DIR}/cargo-deny"
fi

if ! "${CARGO_BIN_DIR}/cargo-audit" --version 2>/dev/null | grep -q '0.23.0'; then
  curl -fsSL -o "${TMPDIR}/cargo-audit.tgz" \
    "https://github.com/rustsec/rustsec/releases/download/cargo-audit%2Fv0.23.0/cargo-audit-x86_64-unknown-linux-musl-v0.23.0.tgz"
  tar -xzf "${TMPDIR}/cargo-audit.tgz" -C "${TMPDIR}"
  cp "${TMPDIR}/cargo-audit-x86_64-unknown-linux-musl-v0.23.0/cargo-audit" "${CARGO_BIN_DIR}/cargo-audit"
  chmod +x "${CARGO_BIN_DIR}/cargo-audit"
fi

if ! "${CARGO_BIN_DIR}/cargo-cyclonedx" --version 2>/dev/null | grep -q '0.5.10'; then
  curl -fsSL -o "${TMPDIR}/cargo-cyclonedx.tar.xz" \
    "https://github.com/CycloneDX/cyclonedx-rust-cargo/releases/download/cargo-cyclonedx-0.5.10/cargo-cyclonedx-x86_64-unknown-linux-musl.tar.xz"
  curl -fsSL -o "${TMPDIR}/cargo-cyclonedx.sha256" \
    "https://github.com/CycloneDX/cyclonedx-rust-cargo/releases/download/cargo-cyclonedx-0.5.10/cargo-cyclonedx-x86_64-unknown-linux-musl.tar.xz.sha256"
  test "$(awk '{print $1}' "${TMPDIR}/cargo-cyclonedx.sha256")" = "$(sha256sum "${TMPDIR}/cargo-cyclonedx.tar.xz" | awk '{print $1}')"
  tar -xJf "${TMPDIR}/cargo-cyclonedx.tar.xz" -C "${TMPDIR}"
  find "${TMPDIR}" -maxdepth 3 -name cargo-cyclonedx -type f -exec cp {} "${CARGO_BIN_DIR}/cargo-cyclonedx" \;
  chmod +x "${CARGO_BIN_DIR}/cargo-cyclonedx"
fi

# 3. Android Rust cross-targets & Android CLI (idempotent)
if command -v rustup >/dev/null 2>&1; then
  INSTALLED="$(rustup target list --installed)"
  for target in aarch64-linux-android x86_64-linux-android; do
    if ! printf '%s\n' "${INSTALLED}" | grep -qx "${target}"; then
      rustup target add "${target}"
    fi
  done
fi

if ! command -v android >/dev/null 2>&1 && [ ! -x "${HOME}/.local/bin/android" ]; then
  curl -fsSL https://dl.google.com/android/cli/latest/linux_x86_64/install.sh | bash || true
fi

# 4. Warm Cargo dependency cache from committed Cargo.lock
if [ -f Cargo.lock ]; then
  cargo fetch --locked
fi

echo "GridMat environment ready."
