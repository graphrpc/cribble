#!/usr/bin/env bash
# Holds every crate that a crate of this workspace brings into a user's build against a list, so
# that no driver, runtime or parser gets there unseen. A new dependency adds its name here.
set -euo pipefail

view="vitrina vitrina-derive vitrina-grammar vitrina-codegen cower rustversion heck proc-macro2 quote syn
  unicode-ident"
tools="cribble-model cribble-codegen cribble-derive $view"
# `serde_core` declares `serde_derive` under `cfg(any())`, which `--target all` lists.
core="cribble packvec serde_core serde_derive typenum"
bad=0

# <crate> <the crates that may stand in its tree>
tree() {
  local crate=$1 found name
  found=$(cargo tree --package "$crate" --all-features --target all --edges normal --prefix none |
    awk 'NF { print $1 }' | sort -u)
  shift
  echo "$crate: $(tr '\n' ' ' <<< "$found")"
  for name in $found; do
    case " $crate $* " in
      *" $name "*) ;;
      *)
        echo "::error::\`$name\` is in the tree of $crate, and not on its list in ci/tree.sh"
        bad=1
        ;;
    esac
  done
}

tree cribble-model $view
tree cribble-codegen $tools
tree cribble-derive $tools
tree cribble $tools $core
tree cribble-sql $tools $core
tree cribble-rusqlite $tools $core cribble-sql rusqlite libsqlite3-sys bitflags fallible-iterator \
  fallible-streaming-iterator smallvec
exit $bad
