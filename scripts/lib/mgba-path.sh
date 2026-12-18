# Sourced: sets $MGBA to the mGBA nightly binary under tools/mgba-nightly (macOS .app or Linux).
find_mgba() {
  local root="$1/tools/mgba-nightly"
  MGBA="$(find "$root" -path '*mGBA.app/Contents/MacOS/mGBA' -type f 2>/dev/null | sort | tail -1)"
  [ -z "$MGBA" ] && MGBA="$(find "$root" \( -name mgba-qt -o -name mGBA \) -type f -perm -u+x 2>/dev/null | sort | tail -1)"
  [ -z "$MGBA" ] && { echo "mGBA nightly not found under tools/mgba-nightly" >&2; return 1; }
  return 0
}
