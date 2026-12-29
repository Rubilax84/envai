#!/bin/sh
# scripts/smoke-mac.sh [envai] [arm64|x86_64]
# Tries on this Mac what the test suite cannot say of another processor: envai
# starts an agent, and recall ranks by meaning with the model. The agent is a
# stub, so this says nothing of a real one's support for the Mac. Everything
# happens in a home of its own; the model is copied from the usual place, or
# from ENVAI_SMOKE_MODEL. The second argument picks one half of the program:
# x86_64 on Apple silicon runs it translated by Rosetta, which the report says.
set -eu

ENVAI=${1:-$(command -v envai || true)}
HALF=${2:-$(uname -m)}
MODEL_ID=multilingual-e5-small-614241f-int8
MODEL=${ENVAI_SMOKE_MODEL:-$HOME/Library/Caches/envai/models/$MODEL_ID}

fail() {
  echo "smoke: $*" >&2
  exit 1
}

[ "$(uname -s)" = Darwin ] || fail "this is for a Mac"
[ -n "$ENVAI" ] && [ -x "$ENVAI" ] || fail "no envai to try: name the program"
ENVAI=$(cd "$(dirname "$ENVAI")" && pwd)/$(basename "$ENVAI")
[ -d "$MODEL" ] || fail "no model at $MODEL: run envai recall --get-model first"
arch "-$HALF" /usr/bin/true 2>/dev/null || fail "this Mac runs no $HALF programs"

AT=$(mktemp -d "${TMPDIR:-/tmp}/envai-smoke.XXXXXX")
trap 'rm -rf "$AT"' EXIT
trap 'exit 1' HUP INT TERM
AT=$(cd "$AT" && pwd -P)
mkdir -p "$AT/home/.claude" "$AT/home/project" "$AT/bin" "$AT/envai/cache/models"
cp -R "$MODEL" "$AT/envai/cache/models/$MODEL_ID"

# In the home of its own, and with nothing of the outer shell.
try() {
  (cd "$AT/home/project" && env -i HOME="$AT/home" ENVAI_DIR="$AT/envai" \
    TMPDIR="$AT" PATH="$AT/bin:/usr/bin:/bin" arch "-$HALF" "$ENVAI" "$@" </dev/null)
}

cat >"$AT/bin/claude" <<'STUB'
#!/bin/sh
echo "stub got: $*"
echo "stub ran as: $(uname -m), translated: $(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)"
STUB
chmod +x "$AT/bin/claude"

VERSION=$(try --version) || fail "envai --version did not run"
try use main >/dev/null || fail "envai use main failed"
STARTED=$(try run -- one 'two words') || fail "envai run failed"
case $STARTED in
*"stub got: one two words"*) ;;
*) fail "the agent was not started as asked: $STARTED" ;;
esac

# Two decisions, neither with a word of the question: only their meaning can
# put one above the other.
SLUG=$(printf %s "$AT/home/project" | sed 's/[^A-Za-z0-9]/-/g')
mkdir -p "$AT/home/.claude/projects/$SLUG"
said() {
  printf '{"type":"user","timestamp":"2026-12-03T1%s:00:00Z","cwd":"%s","message":{"content":"%s"}}\n' \
    "$1" "$AT/home/project" "$2"
}
{
  said 0 "We decided to keep customer records in SQLite because it needs no server."
  said 1 "We decided to paint the kitchen walls green because it is calm."
} >"$AT/home/.claude/projects/$SLUG/5a0c0001-0000-4000-8000-00000000aaaa.jsonl"
FOUND=$(try memory --related "which database holds our clients") || fail "envai memory failed"
case $FOUND in
*" semantic "*) ;;
*) fail "nothing was ranked by meaning: $FOUND" ;;
esac
FIRST=$(printf '%s\n' "$FOUND" | grep 'We decided' | head -1)
case $FIRST in
*SQLite*) ;;
*) fail "the wrong statement came first: $FOUND" ;;
esac

echo "$VERSION on macOS $(sw_vers -productVersion), $(sysctl -n machdep.cpu.brand_string)"
echo "$STARTED" | grep 'stub ran as'
echo "an agent (a stub) started through envai run: yes"
echo "recall ranked by meaning: yes"
