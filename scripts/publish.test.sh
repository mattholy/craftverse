#!/usr/bin/env bash
# Exercise the real publishing commands offline, including a partial upload retry.
set -euo pipefail
script="$PWD/scripts/publish.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
mkdir -p dist/release
export GITHUB_EVENT_NAME=workflow_dispatch GITHUB_REF=refs/heads/main
export GITHUB_REPOSITORY=Example/craftverse GITHUB_ACTOR=fixture GH_TOKEN=fixture
export CV_VERSION=v2026.12.29 GITHUB_SHA=0123456789abcdef0123456789abcdef01234567

python3 - <<'PY'
import json, os, zipfile
build = dict(version=os.environ["CV_VERSION"], sha=os.environ["GITHUB_SHA"])
with zipfile.ZipFile("dist/release/mod_sdk-v2026.12.29.zip", "w") as sdk:
    sdk.writestr("build.json", json.dumps(dict(build, target="sdk", sample=False)))
with open("dist/release/images.json", "w") as images:
    json.dump([dict(build, role=r, id="id-"+r, platform="linux/amd64")
               for r in ("server", "client")], images)
PY

gh() {
  if [[ "$1" == api ]]; then
    if [[ "$mode" == taken ]]; then echo "refs/tags/$CV_VERSION"; fi
    return 0
  fi
  echo "$*" >> create.log
  [[ "$mode" != interrupted ]]
}

docker() {
  local role=server
  if [[ "$*" == *client* ]]; then role=client; fi
  case "$1" in
    login) cat >/dev/null ;;
    load|logout|tag) return 0 ;;
    pull)
      if [[ "$mode" == forbidden ]]; then echo denied >&2; return 1; fi
      if [[ ! -f "pushed-$role" ]]; then echo 'manifest unknown' >&2; return 1; fi ;;
    image)
      if [[ "$*" == *RepoDigests* ]]; then
        printf '["ghcr.io/example/craftverse-%s@sha256:%064d"]\n' "$role" 1
      elif [[ "$mode" == conflict && "$*" == *ghcr.io* ]]; then echo wrong
      else echo "id-$role"; fi ;;
    push) echo "$2" >> "pushed-$role" ;;
    *) return 42 ;;
  esac
}

export -f gh docker
export mode
for mode in taken forbidden interrupted conflict retry; do
  if bash "$script"; then
    [[ "$mode" == retry ]]
  else
    [[ "$mode" != retry ]]
  fi
done
cd dist/release
for role in server client; do
  test "$(cat "pushed-$role")" = "ghcr.io/example/craftverse-$role:$CV_VERSION"
done
test "$(grep -c '^docker pull ' notes.md)" -eq 2
expected="release create $CV_VERSION mod_sdk-$CV_VERSION.zip --target $GITHUB_SHA --title $CV_VERSION --notes-file notes.md"
test "$(grep -Fxc "$expected" create.log)" -eq 2
test "$(wc -l < create.log)" -eq 2
