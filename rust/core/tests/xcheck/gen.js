// Builds eth-sign-requests the way MetaMask does: @ethereumjs/tx getMessageToSign
// + Keystone's @keystonehq/bc-ur-registry-eth EthSignRequest + @ngraveio/bc-ur encoder.
const { Transaction, FeeMarketEIP1559Transaction } = require('@ethereumjs/tx');
const Common = require('@ethereumjs/common').default;
const { EthSignRequest, DataType } = require('@keystonehq/bc-ur-registry-eth');
const { UREncoder } = require('@ngraveio/bc-ur');
const bip39 = require('bip39');
const HDKey = require('hdkey');
const rlp = require('rlp');

const MN = 'abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about';
const seed = bip39.mnemonicToSeedSync(MN);
const master = HDKey.fromMasterSeed(seed);
const xfp = master.fingerprint.toString(16).padStart(8, '0');
const acct = master.derive("m/44'/60'/0'");

function common(chainId) {
  return Common.forCustomChain('mainnet', { name: 'bsc', chainId, networkId: chainId }, 'london');
}
const pad = (h) => h.replace(/^0x/, '').padStart(64, '0');
const transferData = '0xa9059cbb' + pad('0x1111111111111111111111111111111111111111') + pad((12.5e18).toString(16));
const approveData = '0x095ea7b3' + pad('0x2222222222222222222222222222222222222222') + 'f'.repeat(64);

const cases = [
  { name: 'legacy56_native', chainId: 56, legacy: true,
    tx: { nonce: 9, gasPrice: 3000000000, gasLimit: 21000, to: '0x3535353535353535353535353535353535353535', value: '0x14d1120d7b160000', data: '0x' } },
  { name: 'eip1559_56_usdt', chainId: 56, legacy: false,
    tx: { nonce: 3, maxPriorityFeePerGas: 1000000000, maxFeePerGas: 3000000000, gasLimit: 60000, to: '0x55d398326f99059fF775485246999027B3197955', value: 0, data: transferData, accessList: [] } },
  { name: 'legacy97_approve', chainId: 97, legacy: true,
    tx: { nonce: 0, gasPrice: 10000000000, gasLimit: 50000, to: '0x3333333333333333333333333333333333333333', value: 0, data: approveData } },
];

const out = { xfp, xpub: acct.publicExtendedKey, cases: [] };
cases.forEach((c, i) => {
  const t = c.legacy ? Transaction.fromTxData(c.tx, { common: common(c.chainId) })
                     : FeeMarketEIP1559Transaction.fromTxData(c.tx, { common: common(c.chainId) });
  const msg = t.getMessageToSign(false);
  const unsigned = Array.isArray(msg) ? rlp.encode(msg) : msg;
  const uuid = '9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6' + i;
  const req = EthSignRequest.constructETHRequest(Buffer.from(unsigned), c.legacy ? DataType.transaction : DataType.typedTransaction,
    "m/44'/60'/0'/0/0", xfp, uuid, c.chainId, undefined, 'metamask');
  const ur = req.toUR();
  const enc = new UREncoder(ur, 100);
  const parts = [];
  for (let k = 0; k < enc.fragmentsLength + 3; k++) parts.push(enc.nextPart());
  out.cases.push({ name: c.name, chainId: c.chainId, legacy: c.legacy, tx: c.tx, unsigned: unsigned.toString('hex'),
    hash: t.getMessageToSign(true).toString('hex'), cbor: req.toCBOR().toString('hex'), uuid, parts });
});
console.log(JSON.stringify(out, null, 1));
