// Decode Bunker's ur:eth-signature outputs (BUNKER_UR lines) with Keystone's
// @keystonehq/bc-ur-registry-eth ETHSignature, join r || s || v the way
// @metamask/eth-qr-keyring 3.0.2 does for signTypedData/signPersonalMessage,
// and recover the signer with MetaMask's @metamask/eth-sig-util
// (recoverTypedSignature V4, recoverPersonalSignature) and ethers.
//   node typed_verify.js typed_vectors.txt bunker_sigs.txt
const fs = require('fs');
const { URDecoder } = require('@ngraveio/bc-ur');
const { ETHSignature, EthSignRequest } = require('@keystonehq/bc-ur-registry-eth');
const sigUtil = require('@metamask/eth-sig-util');
const { ethers } = require('ethers');
const uuid = require('uuid');

const ME = '0x9858EfFD232B4033E47d90003D41EC34EcaEda94';
const reqs = {};
for (const l of fs.readFileSync(process.argv[2], 'utf8').trim().split('\n')) {
  const p = l.split(' ');
  if (p[0] === 'sign') reqs[p[1]] = EthSignRequest.fromCBOR(Buffer.from(p[2], 'hex'));
}
let ok = true;
for (const l of fs.readFileSync(process.argv[3], 'utf8').trim().split('\n')) {
  const [tag, name, ur] = l.split(' ');
  if (tag !== 'BUNKER_UR') continue;
  const d = new URDecoder(); d.receivePart(ur);
  const s = ETHSignature.fromCBOR(d.resultUR().cbor);
  const req = reqs[name];
  const sig = '0x' + Buffer.concat([s.getSignature().subarray(0, 32), s.getSignature().subarray(32, 64), s.getSignature().subarray(64)]).toString('hex');
  const idMatch = uuid.stringify(s.getRequestId()) === uuid.stringify(req.getRequestId());
  let a, b;
  if (req.getDataType() === 2) {
    const data = JSON.parse(req.getSignData().toString('utf8'));
    a = sigUtil.recoverTypedSignature({ data, signature: sig, version: sigUtil.SignTypedDataVersion.V4 });
    const types = { ...data.types }; delete types.EIP712Domain;
    b = ethers.verifyTypedData(data.domain, types, data.message, sig);
  } else {
    const msg = '0x' + req.getSignData().toString('hex');
    a = sigUtil.recoverPersonalSignature({ data: msg, signature: sig });
    b = ethers.verifyMessage(req.getSignData(), sig);
  }
  const good = idMatch && a.toLowerCase() === ME.toLowerCase() && b === ME && sig.length === 132;
  console.log(JSON.stringify({ name, idMatch, ethSigUtil: a, ethers: b, v: parseInt(sig.slice(130), 16) }));
  ok = ok && good;
}
console.log(ok ? 'ALL OK' : 'MISMATCH');
process.exit(ok ? 0 : 1);
