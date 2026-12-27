#!/bin/sh
set -eu

: "${UPDATE_KEY:?the minisign secret key that goes with assets/update.pub, from a repository secret}"
VERSION=${1:?the version, then the downloads that Sone updates itself from}
shift
PUBLIC=$(dirname "$0")/../assets/update.pub
KEY=$(mktemp)
trap 'rm -f "$KEY"' EXIT
printf '%s\n' "$UPDATE_KEY" >"$KEY"

for FILE; do
  # Sone reads the name and the version from this comment. See crates/update/src/release.rs.
  minisign -S -W -s "$KEY" -m "$FILE" -t "$(basename "$FILE") $VERSION"
  # A release signed with any other key would leave every installed Sone unable to update.
  minisign -V -q -p "$PUBLIC" -m "$FILE"
done
