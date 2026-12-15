#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
gitleaks git --redact=100 --no-banner --log-opts=--all .
gitleaks dir --redact=100 --no-banner planning
