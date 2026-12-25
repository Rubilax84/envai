#!/bin/sh
# Waits until GitLab has checked a commit as main, and fails unless all passed.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
commit=${1:?a commit of main}

# A lost answer is asked for again; four hours is more than any run takes.
tries=0
while [ $tries -lt 960 ]; do
  tries=$((tries + 1))
  status=$(glab api "$PROJECT/pipelines?ref=main&source=push&sha=$commit" 2>/dev/null |
    jq -r 'first(.[]).status // empty' 2>/dev/null) || status=
  case "$status" in
  success) echo "main is green" && exit 0 ;;
  failed | canceled | skipped) die "GitLab's checks of $commit: $status" ;;
  esac
  sleep 15
done
die "GitLab did not finish its checks of $commit"
