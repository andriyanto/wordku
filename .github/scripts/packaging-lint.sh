#!/usr/bin/env bash
# Static checks of the packaging files, no Rust build: shell scripts, the Windows installer source,
# the Linux desktop entry, AppStream metadata and MIME type, the macOS property lists and the two
# Flatpak manifests. Run from the repository root; needs shellcheck, xmllint, desktop-file-validate,
# appstreamcli and python3 with PyYAML (packaging-lint.yml installs them).
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

echo "== shellcheck"
mapfile -t scripts < <(find packaging -type f -name '*.sh' | sort)
shellcheck "${scripts[@]}"

echo "== XML well-formed"
shopt -s nullglob
xml=(packaging/windows/*.wxs packaging/windows/*.wxl packaging/macos/*.plist* packaging/linux/*.xml*)
xmllint --noout "${xml[@]}"

echo "== Windows installer source"
for wxs in packaging/windows/*.wxs; do
  # Windows shows an installer's icon only from an .ico or .exe file.
  if grep -oE '<Icon Id="[^"]*"' "$wxs" | grep -vE '\.(ico|exe)"$'; then
    echo "::error file=$wxs::an Icon Id must end in .ico or .exe"
    exit 1
  fi
  # Two components (or the upgrade code and a component) with one GUID break upgrades and repairs.
  dup=$(grep -oiE '(UpgradeCode|Guid)="[0-9A-F-]{36}"' "$wxs" | cut -d'"' -f2 | sort -f | uniq -di)
  if [ -n "$dup" ]; then
    echo "::error file=$wxs::GUID used more than once: $dup"
    exit 1
  fi
done

echo "== desktop entry"
for df in packaging/linux/*.desktop; do desktop-file-validate "$df"; done

echo "== AppStream metadata"
for mi in packaging/linux/*.metainfo.xml.in; do
  out="$tmp/$(basename "$mi" .in)"
  # The release script fills in the version and date; any valid values do for the check.
  sed -e 's/@VERSION@/0.0.0/' -e 's/@DATE@/2026-01-01/' "$mi" > "$out"
  appstreamcli validate --no-net --explain "$out"
done

echo "== Flatpak manifests"
python3 - <<'PY'
import glob, sys, yaml
src = [f for f in glob.glob("packaging/linux/flatpak/*.yml") if not f.endswith(".bundle.yml")]
bundle = glob.glob("packaging/linux/flatpak/*.bundle.yml")
if src and bundle:
    a, b = yaml.safe_load(open(src[0])), yaml.safe_load(open(bundle[0]))
    # The source build and the bundle must run in the same sandbox.
    for key in ("runtime", "runtime-version", "sdk", "finish-args"):
        if key in a and key in b and a[key] != b[key]:
            sys.exit(f"Flatpak manifests disagree on {key}: {a[key]!r} vs {b[key]!r}")
print("ok")
PY
echo "packaging lint: ok"
