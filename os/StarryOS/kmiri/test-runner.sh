#!/usr/bin/env bash
# Cargo runs tests in the package directory. Keep KMiri's logs in the
# per-boot work directory, just like cargo miri run.
set -eu
cd "$KMIRI_TEST_WORK"
exec cargo-miri runner "$@"
