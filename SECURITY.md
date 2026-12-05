# Security policy

## Supported versions

Only the latest release receives security fixes. Upgrade to it before reporting.

## Reporting a vulnerability

Please do not open a public issue. Report it privately through GitHub: on the repository page, open **Security → Report a vulnerability**.

Include what you found, how to reproduce it, the version (or commit) and your deployment (Docker image, reverse proxy, plugins enabled). You will get an answer within a week. Once a fix is released, the advisory is published with credit to you unless you prefer otherwise.

## Scope

In scope: the Foxing server, the WebAssembly islands, the Docker image and the Compose files in this repository.

Out of scope: third-party plugins, and deployments that ignore the security notes in the README (for example running behind HTTPS without `COOKIE_SECURE=true`). Plugins are trusted code by design: installing one gives it the server's file access.
