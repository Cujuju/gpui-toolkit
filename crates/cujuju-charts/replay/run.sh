#!/bin/sh
# Usage: run.sh <upstream checkout> <directory with esbuild and fancy-canvas 2.1.0> <output> [scenarios] [steps]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
bundle=$(mktemp -t lwc-oracle)
NODE_PATH="$2/node_modules" "$2/node_modules/.bin/esbuild" "$here/oracle.ts" --bundle --platform=node \
	--alias:lwc="$1/src" --define:process.env.NODE_ENV='"development"' --log-level=warning --outfile="$bundle"
node "$bundle" "${4:-60}" "${5:-250}" > "$3"
rm "$bundle"
