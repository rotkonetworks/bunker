#!/usr/bin/env bash
# Regenerate rust/core/erc7730/descriptors from a pinned commit of the
# ERC-7730 clear-signing registry (CC0-1.0):
#   https://github.com/ethereum/clear-signing-erc7730-registry
#
# The descriptors are copied as they are, except that each
# context.contract.deployments list is cut down to chain 56 (BSC), "includes"
# is rewritten to the flattened local file name (owner--file.json), and the
# JSON is re-indented. Included files are copied the same way. Nothing else
# is edited. Only descriptors/ is rewritten: Bigner's own descriptors in
# local/ (CC0, see local/LICENSE) are not touched. The list of files must match FILES in src/erc7730.rs (a unit
# test checks the directory against it).
#
# Usage: rust/core/erc7730/update.sh   (needs git and python3; network)
# Bump REGISTRY_COMMIT on purpose only, then re-run `cargo test` and review
# the diff of descriptors/ by hand: those files decide what Bigner shows.
set -euo pipefail

REGISTRY_URL=https://github.com/ethereum/clear-signing-erc7730-registry.git
REGISTRY_COMMIT=7010e0b2ffb31d5f1b1f718e1bb61ccc4fdda1a5

# Descriptors with a chain 56 deployment that Bigner vendors (registry/ paths).
DESCRIPTORS=(
  ondo-finance/calldata-GMTokenLimitOrder.json
  ondo-finance/calldata-GMTokenManager.json
  1inch/calldata-AggregationRouterV4.json
  1inch/calldata-AggregationRouterV5.json
  1inch/calldata-AggregationRouterV6.json
  kyberswap/calldata-MetaAggregationRouterV2.json
  paraswap/calldata-AugustusSwapper-v5.json
  paraswap/calldata-AugustusSwapper-v6.2.json
  uniswap/calldata-Permit2.json
)

here=$(cd "$(dirname "$0")" && pwd)
out="$here/descriptors"
work=$(mktemp -d)
scripts=$(mktemp -d)
trap 'rm -rf "$work" "$scripts"' EXIT

git -C "$work" init -q
git -C "$work" fetch -q --depth 1 "$REGISTRY_URL" "$REGISTRY_COMMIT"
git -C "$work" -c advice.detachedHead=false checkout -q FETCH_HEAD
test "$(git -C "$work" rev-parse HEAD)" = "$REGISTRY_COMMIT"

cat > "$scripts/vendor.py" <<'PY'
import json, os, sys

reg, out = sys.argv[1], sys.argv[2]
names = sys.argv[3:]
os.makedirs(out, exist_ok=True)
for f in os.listdir(out):
    if f.endswith(".json"):
        os.remove(os.path.join(out, f))

def flat(path):
    # "1inch/common-X.json" -> "1inch--common-X.json"
    return path.replace("/", "--")

todo = list(names)
done = set()
while todo:
    rel = todo.pop(0)
    if rel in done:
        continue
    done.add(rel)
    with open(os.path.join(reg, "registry", rel)) as fh:
        d = json.load(fh)
    ctx = d.get("context", {}).get("contract")
    if ctx is not None:
        ctx["deployments"] = [x for x in ctx.get("deployments", []) if x.get("chainId") == 56]
        if not ctx["deployments"]:
            sys.exit(f"{rel}: no chain 56 deployment")
    inc = d.get("includes")
    if inc is not None:
        target = os.path.normpath(os.path.join(os.path.dirname(rel), inc))
        d["includes"] = flat(target)
        todo.append(target)
    with open(os.path.join(out, flat(rel)), "w") as fh:
        json.dump(d, fh, indent=2, ensure_ascii=False)
        fh.write("\n")
    print("vendored", rel)
PY
python3 -I "$scripts/vendor.py" "$work" "$out" "${DESCRIPTORS[@]}"
echo "registry commit $REGISTRY_COMMIT"
