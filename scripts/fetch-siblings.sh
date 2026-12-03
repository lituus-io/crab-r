#!/usr/bin/env bash
# Author: spicyzhug@gmail.com
# Copyright: lituus-io, all rights reserved
#
# Clone the sibling repositories pinned in .github/siblings next to this
# checkout (the layout every relative path dependency expects). Existing
# directories are kept, so a local workspace is never touched.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
token="${SIBLING_TOKEN:-}"
# The token goes in a header for the clone alone. In the URL it would be
# written into each sibling's .git/config, for every later step to read.
auth=()
if [[ -n "${token}" ]]; then
  basic="$(printf 'x-access-token:%s' "${token}" | base64 | tr -d '\r\n')"
  auth=(-c "http.https://github.com/.extraheader=AUTHORIZATION: basic ${basic}")
fi
while read -r name ref; do
  # A Windows checkout may hand the file over with CRLF line endings.
  ref="${ref%$'\r'}"
  [[ -z "${name}" || "${name}" == \#* ]] && continue
  dest="${root}/../${name}"
  [[ -e "${dest}" ]] && continue
  git ${auth[@]+"${auth[@]}"} -c advice.detachedHead=false clone --quiet --depth 1 --branch "${ref}" \
    "https://github.com/lituus-io/${name}.git" "${dest}"
done < "${root}/.github/siblings"
