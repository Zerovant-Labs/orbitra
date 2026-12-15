#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
suite=$1
case "$suite" in
  critical-ci) exec bash scripts/test-classifier.sh ;;
  critical-release) exec bash scripts/provenance.sh ;;
  critical-spec|critical-agent-sdk|critical-web-docs) source scripts/ci-node.sh ;;
  critical-policy|critical-settlement|critical-cctp|critical-layerzero|critical-axelar|critical-backend) ;;
  *) echo "Unknown critical suite: $suite" >&2; exit 2 ;;
esac
case "$suite" in
  critical-spec)
    python3 -m venv .orbitra/python
    .orbitra/python/bin/python -m pip install --disable-pip-version-check -r scripts/requirements.txt
    exec bash scripts/check-schema.sh ;;
  critical-policy) worker=E01 ;;
  critical-settlement) worker=E02; source scripts/ci-foundry.sh ;;
  critical-cctp) worker=E03 ;;
  critical-layerzero) worker=E04; source scripts/ci-foundry.sh ;;
  critical-axelar) worker=E05 ;;
  critical-backend) worker=E06 ;;
  critical-agent-sdk) worker=E07 ;;
  critical-web-docs) worker=E08 ;;
esac
exec bash scripts/verify-worker.sh "$worker"
