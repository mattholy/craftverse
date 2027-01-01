#!/usr/bin/env bash
# Run only in the main-branch publish job. Never execute a downloaded program.
set -euo pipefail
[[ "$GITHUB_EVENT_NAME" == workflow_dispatch && "$GITHUB_REF" == refs/heads/main ]]
[[ "$CV_VERSION" =~ ^v[0-9]{4}\.[0-9]{2}\.[0-9]{2}$ ]]
cd dist/release
sdk="mod_sdk-$CV_VERSION.zip"
unzip -p "$sdk" build.json | jq -e --arg v "$CV_VERSION" --arg sha "$GITHUB_SHA" \
  '. == {version: $v, sha: $sha, target: "sdk", sample: false}' >/dev/null
jq -e --arg v "$CV_VERSION" --arg sha "$GITHUB_SHA" '
  (map(.role) | sort) == ["client","server"] and
  all(.[]; .version == $v and .sha == $sha and .platform == "linux/amd64")
' images.json >/dev/null

# Lock the version to a new tag. Leave previously published releases untouched.
refs=$(gh api "repos/$GITHUB_REPOSITORY/git/matching-refs/tags/$CV_VERSION" --jq '.[].ref')
if grep -Fxq "refs/tags/$CV_VERSION" <<<"$refs"; then
  echo "Tag already exists: $CV_VERSION" >&2
  exit 1
fi
for role in server client; do
  docker load --input "$role.tar"
  tag="craftverse-release-$role:$CV_VERSION-${GITHUB_SHA:0:12}"
  expected=$(jq -er --arg role "$role" '.[] | select(.role == $role) | .id' images.json)
  test "$(docker image inspect --format '{{.Id}}' "$tag")" = "$expected"
done

echo "$GH_TOKEN" | docker login ghcr.io --username "$GITHUB_ACTOR" --password-stdin
trap 'docker logout ghcr.io' EXIT
owner=$(printf '%s' "${GITHUB_REPOSITORY%/*}" | tr '[:upper:]' '[:lower:]')
printf 'Commit `%s` · Linux/amd64\n\n```sh\n' "$GITHUB_SHA" > notes.md
for role in server client; do
  image="ghcr.io/$owner/craftverse-$role"
  ref="$image:$CV_VERSION"
  id=$(docker image inspect --format '{{.Id}}' "craftverse-release-$role:$CV_VERSION-${GITHUB_SHA:0:12}")
  # On a job retry, reuse a previously pushed tag only if the image is identical.
  if ! docker pull "$ref" 2>pull.log; then
    cat pull.log >&2
    grep -Eqi 'manifest unknown|manifest_unknown|name unknown|name_unknown|: not found' pull.log
    docker tag "$id" "$ref"
    docker push "$ref"
    docker pull "$ref"
  fi
  test "$(docker image inspect --format '{{.Id}}' "$ref")" = "$id"
  digest=$(docker image inspect --format '{{json .RepoDigests}}' "$ref" |
    jq -er --arg prefix "$image@" '.[] | select(startswith($prefix)) | split("@")[1]')
  [[ "$digest" =~ ^sha256:[a-f0-9]{64}$ ]]
  printf 'docker pull %s@%s\n' "$ref" "$digest" >> notes.md
done
printf '```\n\nMod SDK · SHA-256\n\n```\n' >> notes.md
sha256sum "$sdk" >> notes.md
printf '```\n' >> notes.md
gh release create "$CV_VERSION" "$sdk" --target "$GITHUB_SHA" --title "$CV_VERSION" --notes-file notes.md
