#!/usr/bin/env bash
# Write a Meguri deployment into Bunker's three Meguri descriptors
# (local/meguri--calldata-{MeguriPool,ValidatorLock,MeguAuction}.json) and
# print what is left to do by hand.
#
# The descriptors are in the tree with an empty "deployments" list and are not
# in FILES in src/erc7730.rs, so Bunker refuses every Meguri call until this
# has been run AND the printed steps are done. Run it only for a deployment on
# public BSC (56) or BSC Testnet (97). Never for an anvil fork: a fork's
# addresses come from a well-known key, and on the real chain anyone can put
# another contract at them, which Bunker would then label Meguri.
#
# Usage: rust/core/erc7730/meguri-deploy.sh <chain id> <pool> <lock> <auction> <megu>
#   chain id  56 or 97
#   pool      MeguriPool, which is also the mBNB token
#   lock      ValidatorLock
#   auction   MeguAuction
#   megu      the MEGU token (megu() of the lock and of the auction); the
#             lock's amounts are shown in it
#
# Meguri's scripts/deploy.sh writes the addresses to
# bot/out/<net>/addresses.env as VITE_TESTNET_... (VITE_BNB_... for mainnet)
# STAKED_TOKEN_ADDRESS (the pool), LOCK_ADDRESS, AUCTION_ADDRESS and
# MEGU_ADDRESS. Pass them here by hand, after reading them.
#
# Needs python3 and Foundry's cast (for the EIP-55 form of the addresses; no
# network is used). Running it again for the same chain replaces that chain's
# entry. The MEGU address is one constant per descriptor: if chain 56 and
# chain 97 have different MEGU addresses, the lock needs one descriptor file
# per chain, and this script stops instead of writing the second address.
set -euo pipefail

if [ $# -ne 5 ]; then
  sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//' >&2
  exit 2
fi

chain=$1
case "$chain" in
  56) net="BSC"; tokens=BSC_TOKENS ;;
  97) net="BSC Testnet"; tokens=BSC_TESTNET_TOKENS ;;
  *) echo "chain id must be 56 or 97, not $chain" >&2; exit 2 ;;
esac

addrs=()
for a in "$2" "$3" "$4" "$5"; do
  if ! [[ $a =~ ^0x[0-9a-fA-F]{40}$ ]]; then
    echo "$a is not an address (0x and 40 hex digits)" >&2
    exit 2
  fi
  c=$(cast to-check-sum-address "$a")
  # cast only changes the case of the hex digits.
  if ! [[ $c =~ ^0x[0-9a-fA-F]{40}$ ]] ||
    [ "$(printf '%s' "$c" | tr 'A-F' 'a-f')" != "$(printf '%s' "$a" | tr 'A-F' 'a-f')" ]; then
    echo "cast to-check-sum-address $a printed $c" >&2
    exit 1
  fi
  addrs+=("$c")
done
pool=${addrs[0]} lock=${addrs[1]} auction=${addrs[2]} megu=${addrs[3]}
if [ "$(printf '%s\n' "${addrs[@]}" | tr 'A-F' 'a-f' | sort -u | wc -l)" -ne 4 ]; then
  echo "the four addresses must differ" >&2
  exit 2
fi

here=$(cd "$(dirname "$0")" && pwd)
scripts=$(mktemp -d)
trap 'rm -rf "$scripts"' EXIT

cat > "$scripts/deploy.py" <<'PY'
import json, sys

local, chain, pool, lock, auction, megu = sys.argv[1:7]
chain = int(chain)
files = [
    ("meguri--calldata-MeguriPool.json", pool),
    ("meguri--calldata-ValidatorLock.json", lock),
    ("meguri--calldata-MeguAuction.json", auction),
]
out = []
for name, address in files:
    path = f"{local}/{name}"
    with open(path) as f:
        d = json.load(f)
    deployments = d["context"]["contract"]["deployments"]
    others = [x for x in deployments if x["chainId"] != chain]
    if "ValidatorLock" in name or "MeguAuction" in name:
        constants = d["metadata"].setdefault("constants", {})
        old = constants.get("megu")
        if others and old is not None and old.lower() != megu.lower():
            sys.exit(
                f"{name} already has MEGU {old} for chain "
                f"{', '.join(str(x['chainId']) for x in others)}. A descriptor has one MEGU "
                f"constant, so chain {chain} with MEGU {megu} needs its own copy of the file "
                "(same display section, its own deployment and constant). Nothing was written."
            )
        constants["megu"] = megu
    d["context"]["contract"]["deployments"] = sorted(
        others + [{"chainId": chain, "address": address}], key=lambda x: x["chainId"]
    )
    out.append((path, d))
# Written only after every file passed its checks.
for path, d in out:
    with open(path, "w") as f:
        json.dump(d, f, indent=2, ensure_ascii=False)
        f.write("\n")
    print(f"wrote {path}")
PY

python3 "$scripts/deploy.py" "$here/local" "$chain" "$pool" "$lock" "$auction" "$megu"

low() { printf '%s' "${1#0x}" | tr 'A-F' 'a-f'; }
short() { printf '%s…%s' "${1:0:6}" "${1: -4}"; }

cat <<EOF

Chain $chain ($net) is now in the three descriptor files. Bunker still refuses
Meguri calls until the steps below are done. RPC is a public $net endpoint.

1. Check the deployment on chain $chain. Each address must have code, and the
   contracts must name each other:

     cast code $pool --rpc-url \$RPC | head -c 20      # not 0x
     cast code $lock --rpc-url \$RPC | head -c 20
     cast code $auction --rpc-url \$RPC | head -c 20
     cast code $megu --rpc-url \$RPC | head -c 20
     cast call $lock 'megu()(address)' --rpc-url \$RPC      # $megu
     cast call $auction 'megu()(address)' --rpc-url \$RPC   # $megu
     cast call $auction 'lock()(address)' --rpc-url \$RPC   # $lock
     cast call $auction 'pool()(address)' --rpc-url \$RPC   # $pool
     cast call $pool 'symbol()(string)' --rpc-url \$RPC     # mBNB
     cast call $pool 'decimals()(uint8)' --rpc-url \$RPC    # 18
     cast call $megu 'symbol()(string)' --rpc-url \$RPC     # MEGU
     cast call $megu 'decimals()(uint8)' --rpc-url \$RPC    # 18

   The four addresses must come from Meguri's published deployment, not only
   from a local file: say in the comment of step 2 where they were published.

2. rust/core/src/erc7730.rs, register the files (skip if already done for the
   other chain). At the end of FILES, with the source and date in a comment:

    // Meguri: <where the addresses are published>, fetched <date>; each has
    // code on chain $chain (eth_getCode, <date>), and megu()/lock()/pool()
    // of the lock and the auction return the other addresses.
    (
        MEGURI_POOL,
        include_str!("../erc7730/local/meguri--calldata-MeguriPool.json"),
    ),
    (
        MEGURI_LOCK,
        include_str!("../erc7730/local/meguri--calldata-ValidatorLock.json"),
    ),
    (
        MEGURI_AUCTION,
        include_str!("../erc7730/local/meguri--calldata-MeguAuction.json"),
    ),

   In LOCAL_FILES:

    MEGURI_POOL,
    MEGURI_LOCK,
    MEGURI_AUCTION,

   Move the three MEGURI_* name constants from the tests module up next to
   PANCAKE_V2. In the tests module:
   - SUPPORTED, add:

        (
            MEGURI_POOL,
            &[
                "acceptOwnership",
                "addRewards",
                "cancelUnlockRequest",
                "claimUnbonded",
                "instantRedeem",
                "redeem",
                "requestUnlock",
                "setAllocator",
                "setBufferBps",
                "setInstantRedeemFee",
                "setMintingPaused",
                "submit",
                "transferOwnership",
                "unstakeForExits",
            ],
        ),
        (
            MEGURI_LOCK,
            &["lock", "lockFor", "requestUnlock", "sync", "withdraw"],
        ),
        (MEGURI_AUCTION, &["bid", "claim", "claimAndLock", "sweep"]),

   - vendored_files_are_all_listed: delete the MEGURI_PENDING filter line.
   - delete the test meguri_files_are_not_registered (its claims are now
     false). The other meguri_* tests keep working: they bind the files
     to the vectors' made-up addresses on chain 31337, whatever the files'
     own deployments are.
   - add a vector of a real transaction per contract to
     tests/erc7730.rs once there is one (through display::describe_call).

3. rust/core/src/display.rs, add both tokens to $tokens, with the symbol and
   decimals read on chain in step 1:

    // Meguri: mBNB is the pool itself, MEGU the token of its lock and
    // auction (<where published>, fetched <date>). Symbol and decimals:
    // symbol() and decimals() on chain $chain the same day.
    (
        hex20("$(low "$pool")"),
        Builtin {
            symbol: "mBNB",
            decimals: 18,
        },
    ),
    (
        hex20("$(low "$megu")"),
        Builtin {
            symbol: "MEGU",
            decimals: 18,
        },
    ),

   (Copy the shape of the neighbouring entries if Builtin has changed.)
   Without this, mBNB and MEGU amounts are shown as raw integers of an
   unknown token, with a warning. display::tests::builtin_tokens_are_keyed_by_chain
   requires that no chain 56 token address is also in the chain 97 table:
   if a Meguri address is the same on both chains, that test has to
   allow it.

4. rust/core/README.md, "Bunker's own descriptors" table: add the rows, with
   chain 56 first and chain 97 second as in the other rows ("not deployed"
   for a chain without one), and replace the "Meguri" paragraph below the
   table with the address source and the date of the eth_getCode check:

| Meguri Pool (mBNB) | chain $chain \`$(short "$pool")\` | submit, requestUnlock, cancelUnlockRequest, redeem, instantRedeem, unstakeForExits, claimUnbonded, addRewards, setAllocator, setMintingPaused, setInstantRedeemFee, setBufferBps, transferOwnership, acceptOwnership |
| Meguri Validator Lock | chain $chain \`$(short "$lock")\` | lock, lockFor, requestUnlock, withdraw, sync |
| Meguri MEGU Auction | chain $chain \`$(short "$auction")\` | bid, claim, claimAndLock, sweep |

   NOTICE ("Bunker's own ERC-7730 descriptors"): add Meguri to the list of
   local files.

5. From rust/: cargo fmt -p bunker_core, cargo clippy --locked
   --all-targets -- -D warnings, cargo test --locked. Then review
   git diff rust/core/erc7730/local by hand: those files decide what Bunker
   shows.
EOF
