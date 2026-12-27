#!/usr/bin/env bash
# Builds ArmoredElytraSync.jar with a JDK 21 or newer.
# PAPER_LIBS is the libraries folder of a Paper server that has started once.
set -euo pipefail
cd "$(dirname "$0")"
: "${PAPER_LIBS:?set PAPER_LIBS to the libraries folder of a Paper server}"
SEP=:; case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) SEP=';';; esac
CP=$(find "$PAPER_LIBS" -name '*.jar' | while read -r f; do [ "$SEP" = ';' ] && cygpath -m "$f" || echo "$f"; done | paste -sd "$SEP" -)
rm -rf out && mkdir out
javac --release 21 -proc:none -cp "$CP" -d out src/dev/geddes/armoredelytrasync/*.java
cp src/plugin.yml ../LICENSE out/
jar --create --file ArmoredElytraSync-0.1.2.jar -C out .
