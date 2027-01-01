#!/usr/bin/env bash
# Builds one version of SQLite from the source that its authors publish: the shell, `sqlite3`, and
# the library, `libsqlite3.so.0`, which Python loads once LD_LIBRARY_PATH names the folder. Another
# version adds the path of its archive here, and the checksum.
#
#     bash ci/sqlite.sh 3.46.1 <folder>
set -euo pipefail

version=$1 folder=$2
case $version in
  3.46.1)
    archive=2024/sqlite-amalgamation-3460100.zip
    sha256=77823cb110929c2bcb0f5d48e4833b5c59a8a6e40cdea3936b99e199dbbe5784
    ;;
  3.54.0)
    archive=2026/sqlite-amalgamation-3540000.zip
    sha256=68e913b0fe8ec6b4e5f391c594a28872884e80d6cd042a1e50c957be46b5aa4d
    ;;
  *)
    echo "::error::ci/sqlite.sh has no checksum of SQLite $version"
    exit 1
    ;;
esac

mkdir -p "$folder"
cd "$folder"
curl --fail --silent --show-error --location --retry 3 --output sources.zip \
  "https://www.sqlite.org/$archive"
echo "$sha256  sources.zip" | sha256sum -c -
unzip -q -j sources.zip -d sources
cc -O1 -w -fPIC -c sources/sqlite3.c -o sqlite3.o
cc -O1 -w sources/shell.c sqlite3.o -lm -o sqlite3
cc -shared sqlite3.o -lm -o libsqlite3.so.0
./sqlite3 --version
