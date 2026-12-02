#!/usr/bin/env bash
# Wipes the test sandbox's data folder (data-test) so the smoke test can run
# against a fresh server. Stop the sandbox first; start it again afterwards.
set -euo pipefail
cd "$(dirname "$0")/.."
rm -rf data-test
echo "data-test wiped. Start the sandbox again (launch config yavka-test, setup code SMOKE-TEST-CODE)."
