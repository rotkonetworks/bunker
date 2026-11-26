# Third oracle for ../typed_vectors.txt: Python eth_account recomputes every
# digest (encode_typed_data(full_message=...) / encode_defunct) and every
# signature with the same key, and recovers the signer from Bunker's
# signatures (lines "BUNKER <name> <signature hex>" in the second file, from
# `cargo test --test typed_data dump_signatures -- --ignored --nocapture`).
#   python3 typed_check.py typed_vectors.txt bunker_sigs.txt
import json, sys, warnings
warnings.filterwarnings("ignore")
import cbor2
from eth_account import Account
from eth_account.messages import encode_typed_data, encode_defunct, _hash_eip191_message

Account.enable_unaudited_hdwallet_features()
MN = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
acct = Account.from_mnemonic(MN, account_path="m/44'/60'/0'/0/0")

def signable(kind_data, payload):
    if kind_data == 2:
        return encode_typed_data(full_message=json.loads(payload.decode("utf-8")))
    return encode_defunct(primitive=payload)

ok = True
cases = {}
for line in open(sys.argv[1]):
    parts = line.split()
    if not parts:
        continue
    if parts[0] == "hash":
        _, name, doc, digest = parts
        m = encode_typed_data(full_message=json.loads(bytes.fromhex(doc).decode("utf-8")))
        got = _hash_eip191_message(m).hex()
        print(name, "digest", got == digest)
        ok &= got == digest
        continue
    _, name, req, digest, sig = parts
    r = cbor2.loads(bytes.fromhex(req))
    m = signable(r[3], r[2])
    got = _hash_eip191_message(m).hex()
    s = acct.sign_message(m).signature.hex().removeprefix("0x")
    print(name, "digest", got == digest, "signature", s == sig, "no request chain id", 4 not in r)
    ok &= got == digest and s == sig
    cases[name] = m

if len(sys.argv) > 2:
    for line in open(sys.argv[2]):
        parts = line.split()
        if len(parts) != 3 or parts[0] != "BUNKER":
            continue
        _, name, sig = parts
        who = Account.recover_message(cases[name], signature=bytes.fromhex(sig))
        v = bytes.fromhex(sig)[64]
        print(name, "bunker signature recovers to", who, "v", v)
        ok &= who == acct.address and v in (27, 28)

print("ALL OK" if ok else "MISMATCH")
sys.exit(0 if ok else 1)
