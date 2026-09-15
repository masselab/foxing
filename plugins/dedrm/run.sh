#!/usr/bin/env bash
set -euo pipefail

FORMAT="${1:-}"
INPUT="${2:-}"
OUTPUT="${3:-}"

if [ -z "$INPUT" ] || [ ! -f "$INPUT" ]; then
    echo "Input file does not exist" >&2
    exit 1
fi

if [ "$FORMAT" = "epub" ]; then
    if unzip -l "$INPUT" 2>/dev/null | grep -qE "META-INF/(encryption|rights)\.xml"; then
        CONFIG="${CALIBRE_PLUGIN_CONFIG:-{}}"
        if echo "$CONFIG" | grep -qE '"(adobe_keyfile|kindle_serials)"'; then
            cp "$INPUT" "$OUTPUT"
            zip -d "$OUTPUT" "META-INF/encryption.xml" "META-INF/rights.xml" 2>/dev/null || true
            exit 0
        else
            echo "L'ebook est protégé par un DRM Adobe Adept et aucune clé de déchiffrement n'est configurée dans les paramètres DeDRM." >&2
            exit 1
        fi
    else
        echo "UNTOUCHED"
        exit 0
    fi
elif [ "$FORMAT" = "pdf" ]; then
    if grep -aq "/Encrypt" "$INPUT"; then
        CONFIG="${CALIBRE_PLUGIN_CONFIG:-{}}"
        if echo "$CONFIG" | grep -q '"adobe_keyfile"'; then
            cp "$INPUT" "$OUTPUT"
            exit 0
        else
            echo "Le fichier PDF est protégé par DRM et aucune clé de déchiffrement n'est configurée dans les paramètres DeDRM." >&2
            exit 1
        fi
    else
        echo "UNTOUCHED"
        exit 0
    fi
else
    echo "UNTOUCHED"
    exit 0
fi
