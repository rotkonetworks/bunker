#!/usr/bin/env python3
"""Cross-checks Bunker's SLIP-39 shares with python-shamir-mnemonic (MIT).

    cargo test --test slip39 dump_for_python -- --ignored --nocapture \
        | grep -E '^(SET|SECRET|SHARE) ' > bunker_shares.txt
    python3 -I slip39.py /path/to/python-shamir-mnemonic bunker_shares.txt

Every threshold-subset of each Bunker set must combine to the printed
secret (passphrase "TREZOR"), no smaller subset may, and every share must
be non-extendable (ext = 0). Then prints python-made ext = 0 sets in the
same format for the Rust fixtures.
"""
import itertools
import sys

sys.path.insert(0, sys.argv[1])
from shamir_mnemonic import shamir  # noqa: E402
from shamir_mnemonic.share import Share  # noqa: E402

sets = []
for line in open(sys.argv[2]):
    key, _, rest = line.strip().partition(" ")
    if key == "SET":
        t, n = map(int, rest.split())
        sets.append([t, n, None, []])
    elif key == "SECRET":
        sets[-1][2] = bytes.fromhex(rest)
    elif key == "SHARE":
        sets[-1][3].append(rest)

subsets = 0
for t, n, ms, shares in sets:
    assert len(shares) == n
    for s in shares:
        share = Share.from_mnemonic(s)
        assert not share.extendable, "share is extendable"
        assert share.iteration_exponent == 1
        assert (share.group_threshold, share.group_count, share.member_threshold) == (1, 1, t)
    for combo in itertools.combinations(shares, t):
        assert shamir.combine_mnemonics(list(combo), b"TREZOR") == ms
        subsets += 1
    for combo in itertools.combinations(shares, t - 1):
        try:
            shamir.combine_mnemonics(list(combo), b"TREZOR")
        except shamir.MnemonicError:
            continue
        raise SystemExit("a smaller subset combined")
print(f"OK {len(sets)} Bunker sets, {subsets} subsets, all ext=0")

for t, n in [(2, 3), (3, 5)]:
    ms = bytes(range(32))
    group = shamir.generate_mnemonics(1, [(t, n)], ms, b"TREZOR", extendable=False, iteration_exponent=1)[0]
    print("PYSET", t, n, ms.hex())
    for s in group:
        print("PYSHARE", s)
