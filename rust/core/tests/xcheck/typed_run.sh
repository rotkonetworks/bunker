#!/bin/sh
# Regenerates ../typed_vectors.txt and checks Bunker's typed-data and
# personal-message signatures against independent implementations.
# Needs node with @metamask/eth-sig-util@8, ethers@6,
# @keystonehq/bc-ur-registry-eth, @ngraveio/bc-ur and uuid on NODE_PATH, and
# a python3 with eth_account and cbor2 (eth_account 0.13 fails to import on
# Python 3.14; 3.12 works).
#   NODE_PATH=/path/to/node_modules PYTHON=python3.12 ./typed_run.sh
set -e
here=$(cd "$(dirname "$0")" && pwd)
py=${PYTHON:-python3}
work=$(mktemp -d)
cd "$work"
node "$here/typed.js" > typed_vectors.txt          # requests as MetaMask builds them
cmp typed_vectors.txt "$here/../typed_vectors.txt" || echo "NOTE: vectors differ from the committed ones"
(cd "$here/../../.." && cargo test -q --test typed_data dump_signatures -- --ignored --nocapture) \
  | grep '^BUNKER' > bunker_sigs.txt
"$py" "$here/typed_check.py" typed_vectors.txt bunker_sigs.txt   # eth_account
node "$here/typed_verify.js" typed_vectors.txt bunker_sigs.txt   # eth-sig-util, ethers
echo "fixtures in $work"
