import json, sys, warnings
warnings.filterwarnings("ignore")
from eth_account import Account
Account.enable_unaudited_hdwallet_features()
MN = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
acct = Account.from_mnemonic(MN, account_path="m/44'/60'/0'/0/0")
fx = json.load(open(sys.argv[1]))
out = {"address": acct.address, "cases": {}}
for c in fx["cases"]:
    t = dict(c["tx"]); t["chainId"] = c["chainId"]
    t["gas"] = t.pop("gasLimit")
    if isinstance(t["value"], str): t["value"] = int(t["value"], 16)
    if t["data"] == "0x": t["data"] = b""
    if not c["legacy"]: t["type"] = 2
    s = acct.sign_transaction(t)
    out["cases"][c["name"]] = {"r": "%064x" % s.r, "s": "%064x" % s.s, "v": s.v, "raw": s.raw_transaction.hex() if hasattr(s, "raw_transaction") else s.rawTransaction.hex()}
print(json.dumps(out, indent=1))
