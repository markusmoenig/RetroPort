#!/bin/sh
set -eu

exec "$(dirname -- "$0")/fetch-apple-cores.sh" ios
