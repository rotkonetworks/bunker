#!/bin/sh
# Regenerates and checks the vectors in ../vectors.rs against independent
# implementations. Needs node with @ethereumjs/tx@3, @ethereumjs/common@2,
# @keystonehq/bc-ur-registry(-eth), @ngraveio/bc-ur, bip39, hdkey, rlp, uuid
# on NODE_PATH, and python3 with eth_account.
#   NODE_PATH=/path/to/node_modules ./run.sh
set -e
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
cd "$work"
node "$here/gen.js" > fixtures.json            # requests as MetaMask builds them
python3 "$here/sign.py" fixtures.json > py_sigs.json   # eth_account signatures
(cd "$here/../../.." && cargo test -q --test vectors dump_for_js -- --ignored --nocapture) \
  | grep -E '^(HDKEY|SIG) ' > bigner_out.txt
node "$here/verify.js"                          # decode + apply Bigner's output
echo "fixtures in $work"
