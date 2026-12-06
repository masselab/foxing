#!/usr/bin/env bash
set -euo pipefail

runner="${RUNNER_NAME:-local}"

docker ps -aq --filter "label=foxing-ci=$runner" | xargs -r docker rm -f
if [ -n "${COMPOSE_PROJECT_NAME:-}" ]; then
    docker ps -aq --filter "label=com.docker.compose.project=$COMPOSE_PROJECT_NAME" | xargs -r docker rm -f
    docker volume ls -q --filter "label=com.docker.compose.project=$COMPOSE_PROJECT_NAME" | xargs -r docker volume rm
fi

docker builder prune -f --max-used-space "${CI_BUILD_CACHE_MAX:-6gb}" > /dev/null
