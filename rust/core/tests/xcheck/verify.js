// Decode Bigner's URs with Keystone's JS registry and apply signatures the way
// MetaMask's QR keyring does (r=sig[0:32], s=sig[32:64], v=sig[64:], tx.toJSON()+{r,s,v}).
const fs = require('fs');
const { URDecoder } = require('@ngraveio/bc-ur');
const { CryptoHDKey } = require('@keystonehq/bc-ur-registry');
const { ETHSignature } = require('@keystonehq/bc-ur-registry-eth');
const { Transaction, FeeMarketEIP1559Transaction } = require('@ethereumjs/tx');
const Common = require('@ethereumjs/common').default;
const uuid = require('uuid');

const fx = JSON.parse(fs.readFileSync('fixtures.json'));
const py = JSON.parse(fs.readFileSync('py_sigs.json'));
const lines = fs.readFileSync('bigner_out.txt', 'utf8').trim().split('\n');
function decode(s) { const d = new URDecoder(); d.receivePart(s); if (!d.isSuccess()) throw new Error('ur'); return d.resultUR(); }
let ok = true;
for (const l of lines) {
  const parts = l.split(' ');
  if (parts[0] === 'HDKEY') {
    const ur = decode(parts[1]);
    const k = CryptoHDKey.fromCBOR(ur.cbor);
    const xpub = k.getBip32Key();
    const res = {
      type: ur.type, xpub, match: xpub === fx.xpub,
      xfp: k.getOrigin().getSourceFingerprint().toString('hex'),
      hdPath: 'm/' + k.getOrigin().getPath(), children: k.getChildren().getPath(),
      name: k.getName(), note: k.getNote(),
    };
    console.log(JSON.stringify(res)); ok = ok && res.match && res.xfp === fx.xfp && res.children === '0/*' && res.hdPath === "m/44'/60'/0'";
  } else {
    const name = parts[1];
    const ur = decode(parts[2]);
    const sig = ETHSignature.fromCBOR(ur.cbor);
    const c = fx.cases.find(x => x.name === name);
    const reqId = uuid.stringify(sig.getRequestId());
    const s = sig.getSignature();
    const r = s.subarray(0, 32), ss = s.subarray(32, 64), v = s.subarray(64);
    const common = Common.forCustomChain('mainnet', { name: 'bsc', chainId: c.chainId, networkId: c.chainId }, 'london');
    const T = c.legacy ? Transaction : FeeMarketEIP1559Transaction;
    const t = T.fromTxData(c.tx, { common });
    const signed = T.fromTxData({ ...t.toJSON(), r, s: ss, v }, { common });
    const raw = '0x' + signed.serialize().toString('hex');
    const sender = signed.getSenderAddress().toString();
    const res = { name, type: ur.type, reqIdMatch: reqId === c.uuid, sender, rawMatchesEthAccount: raw === py.cases[name].raw, sigLen: s.length };
    console.log(JSON.stringify(res));
    ok = ok && res.reqIdMatch && res.rawMatchesEthAccount && sender.toLowerCase() === py.address.toLowerCase() && s.length === 65;
  }
}
console.log(ok ? 'ALL OK' : 'MISMATCH');
