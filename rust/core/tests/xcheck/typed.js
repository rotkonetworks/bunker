// Builds typed-data and personal-message sign requests the way MetaMask's QR
// keyring does (@metamask/eth-qr-keyring 3.0.2 Device.signTypedData /
// signPersonalMessage, the same as Keystone's @keystonehq/base-eth-keyring
// 0.15.1): sign-data = UTF-8 of JSON.stringify(typedData) with data type 2,
// or the raw message bytes with data type 3; no chain id; the account address;
// wrapped by Keystone's @keystonehq/bc-ur-registry-eth EthSignRequest.
//
// Expected digests come from two independent hashers, MetaMask's
// @metamask/eth-sig-util (TypedDataUtils.eip712Hash, V4; hashPersonalMessage)
// and ethers v6 (TypedDataEncoder.hash, hashMessage), which must agree. The
// expected signatures come from eth-sig-util signTypedData / personalSign
// with the same key (RFC 6979, so Bunker must match byte for byte).
//
// Prints ../typed_vectors.txt lines on stdout:
//   sign <name> <request cbor hex> <digest hex> <signature hex>
//   hash <name> <typed-data JSON hex> <digest hex>
const { EthSignRequest, DataType } = require('@keystonehq/bc-ur-registry-eth');
const sigUtil = require('@metamask/eth-sig-util');
const { ethers } = require('ethers');
const { hashPersonalMessage } = require('@ethereumjs/util');

const MN = 'abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about';
const root = ethers.HDNodeWallet.fromPhrase(MN, undefined, "m/44'/60'/0'");
const xfp = ethers.HDNodeWallet.fromPhrase(MN, undefined, 'm').fingerprint.slice(2);
const wallet = root.derivePath('0/0');
const key = Buffer.from(wallet.privateKey.slice(2), 'hex');
const ME = wallet.address; // 0x9858EfFD232B4033E47d90003D41EC34EcaEda94

const D = (extra) => [
  ...(extra.name ? [{ name: 'name', type: 'string' }] : []),
  ...(extra.version ? [{ name: 'version', type: 'string' }] : []),
  { name: 'chainId', type: 'uint256' },
  { name: 'verifyingContract', type: 'address' },
];
const USDT = '0x55d398326f99059fF775485246999027B3197955';
const WBNB = '0xbb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c';
const PANCAKE_PERMIT2 = '0x31c2F6fcFf4F8759b3Bd5Bf0e1084A055615c768';
const UNI_PERMIT2 = '0x000000000022D473030F116dDEE9F6B43aC78BA3';
const UR_INFINITY = '0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB';
const PERMIT_DETAILS = [
  { name: 'token', type: 'address' }, { name: 'amount', type: 'uint160' },
  { name: 'expiration', type: 'uint48' }, { name: 'nonce', type: 'uint48' },
];

const signCases = [
  { name: 'pancake_permit2_single', data: {
    types: { EIP712Domain: D({ name: 1 }), PermitSingle: [{ name: 'details', type: 'PermitDetails' }, { name: 'spender', type: 'address' }, { name: 'sigDeadline', type: 'uint256' }], PermitDetails: PERMIT_DETAILS },
    primaryType: 'PermitSingle',
    domain: { name: 'Permit2', chainId: 56, verifyingContract: PANCAKE_PERMIT2 },
    message: { details: { token: USDT, amount: '1461501637330902918203684832716283019655932542975', expiration: '281474976710655', nonce: '3' }, spender: UR_INFINITY, sigDeadline: '1767225600' } } },
  { name: 'uniswap_permit2_batch', data: {
    types: { EIP712Domain: D({ name: 1 }), PermitBatch: [{ name: 'details', type: 'PermitDetails[]' }, { name: 'spender', type: 'address' }, { name: 'sigDeadline', type: 'uint256' }], PermitDetails: PERMIT_DETAILS },
    primaryType: 'PermitBatch',
    domain: { name: 'Permit2', chainId: 56, verifyingContract: UNI_PERMIT2 },
    message: { details: [
      { token: USDT, amount: '25000000000000000000', expiration: '1767225600', nonce: '0' },
      { token: WBNB, amount: '1500000000000000000', expiration: '1767225600', nonce: 1 }],
      spender: '0x2222222222222222222222222222222222222222', sigDeadline: '1767225600' } } },
  { name: 'uniswap_permit2_transfer_from', data: {
    types: { EIP712Domain: D({ name: 1 }), PermitTransferFrom: [{ name: 'permitted', type: 'TokenPermissions' }, { name: 'spender', type: 'address' }, { name: 'nonce', type: 'uint256' }, { name: 'deadline', type: 'uint256' }], TokenPermissions: [{ name: 'token', type: 'address' }, { name: 'amount', type: 'uint256' }] },
    primaryType: 'PermitTransferFrom',
    domain: { name: 'Permit2', chainId: '56', verifyingContract: UNI_PERMIT2 },
    message: { permitted: { token: WBNB, amount: '0x0de0b6b3a7640000' }, spender: '0x3333333333333333333333333333333333333333', nonce: '7', deadline: 1767225600 } } },
  { name: 'eip2612_usdt', data: {
    types: { EIP712Domain: D({ name: 1, version: 1 }), Permit: [{ name: 'owner', type: 'address' }, { name: 'spender', type: 'address' }, { name: 'value', type: 'uint256' }, { name: 'nonce', type: 'uint256' }, { name: 'deadline', type: 'uint256' }] },
    primaryType: 'Permit',
    domain: { name: 'Tether USD', version: '1', chainId: 56, verifyingContract: USDT },
    message: { owner: ME, spender: '0x4444444444444444444444444444444444444444', value: '100000000000000000000', nonce: '0', deadline: '1767225600' } } },
  { name: 'eip2612_unknown_unlimited', data: {
    types: { EIP712Domain: D({ name: 1, version: 1 }), Permit: [{ name: 'owner', type: 'address' }, { name: 'spender', type: 'address' }, { name: 'value', type: 'uint256' }, { name: 'nonce', type: 'uint256' }, { name: 'deadline', type: 'uint256' }] },
    primaryType: 'Permit',
    domain: { name: 'Some Token', version: '2', chainId: '0x38', verifyingContract: '0x5555555555555555555555555555555555555555' },
    message: { owner: ME, spender: '0x6666666666666666666666666666666666666666', value: '0x' + 'f'.repeat(64), nonce: '12', deadline: '0x' + 'f'.repeat(64) } } },
  { name: 'oneinch_v6_order', data: {
    types: { EIP712Domain: D({ name: 1, version: 1 }), Order: [{ name: 'salt', type: 'uint256' }, { name: 'maker', type: 'address' }, { name: 'receiver', type: 'address' }, { name: 'makerAsset', type: 'address' }, { name: 'takerAsset', type: 'address' }, { name: 'makingAmount', type: 'uint256' }, { name: 'takingAmount', type: 'uint256' }, { name: 'makerTraits', type: 'uint256' }] },
    primaryType: 'Order',
    domain: { name: '1inch Aggregation Router', version: '6', chainId: 56, verifyingContract: '0x111111125421cA6dc452d289314280a0f8842A65' },
    message: { salt: '1777600000123', maker: ME, receiver: '0x0000000000000000000000000000000000000000', makerAsset: USDT, takerAsset: WBNB, makingAmount: '2500000000000000000000', takingAmount: '4000000000000000000', makerTraits: '562949953421312' } } },
];

const messages = [
  { name: 'personal_sign_in', text: 'Sign in to example.com\n\nURI: https://example.com\nNonce: 8f3a2c\nIssued At: 2026-11-26T12:00:00Z' },
];

// Hashing-only documents: types Bunker cannot show (so it refuses to sign
// them) but must hash exactly like the oracles.
const hashCases = [
  { name: 'mail_spec_chain56', data: {
    types: { EIP712Domain: D({ name: 1, version: 1 }), Person: [{ name: 'name', type: 'string' }, { name: 'wallet', type: 'address' }], Mail: [{ name: 'from', type: 'Person' }, { name: 'to', type: 'Person' }, { name: 'contents', type: 'string' }] },
    primaryType: 'Mail',
    domain: { name: 'Ether Mail', version: '1', chainId: 56, verifyingContract: '0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC' },
    message: { from: { name: 'Cow', wallet: '0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826' }, to: { name: 'Bob', wallet: '0xbBbBBBBbbBBBbbbBbbBbbbbBBbBbbbbBbBbbBBbB' }, contents: 'Hello, Bob!' } } },
  { name: 'everything', data: {
    types: {
      EIP712Domain: [{ name: 'name', type: 'string' }, { name: 'version', type: 'string' }, { name: 'chainId', type: 'uint256' }, { name: 'verifyingContract', type: 'address' }, { name: 'salt', type: 'bytes32' }],
      Group: [{ name: 'title', type: 'string' }, { name: 'members', type: 'Member[]' }, { name: 'grid', type: 'int16[2][]' }, { name: 'tags', type: 'bytes4[3]' }, { name: 'blob', type: 'bytes' }, { name: 'ok', type: 'bool' }, { name: 'lead', type: 'Member' }],
      Member: [{ name: 'who', type: 'address' }, { name: 'score', type: 'int256' }, { name: 'small', type: 'uint8' }, { name: 'tag', type: 'Tag' }],
      Tag: [{ name: 'label', type: 'string' }, { name: 'id', type: 'bytes32' }],
    },
    primaryType: 'Group',
    domain: { name: 'Test', version: '7', chainId: 56, verifyingContract: '0x1111111111111111111111111111111111111111', salt: '0x' + '0f'.repeat(32) },
    message: {
      title: 'Grüße 😀 "quoted"',
      members: [
        { who: '0x2222222222222222222222222222222222222222', score: '-57896044618658097711785492504343953926634992332820282019728792003956564819968', small: 255, tag: { label: '', id: '0x' + 'ab'.repeat(32) } },
        { who: ME, score: -1, small: '0x00', tag: { label: 'x', id: '0x' + '00'.repeat(32) } },
      ],
      grid: [[-32768, 32767], ['-1', '0']],
      tags: ['0xdeadbeef', '0x00000000', '0xffffffff'],
      blob: '0x' + '42'.repeat(100),
      ok: false,
      lead: { who: USDT, score: '57896044618658097711785492504343953926634992332820282019728792003956564819967', small: 1, tag: { label: 'lead', id: '0x' + '01'.repeat(32) } },
    } } },
  { name: 'empty_arrays', data: {
    types: { EIP712Domain: D({}), Box: [{ name: 'items', type: 'Item[]' }, { name: 'ids', type: 'uint256[]' }], Item: [{ name: 'v', type: 'uint256' }] },
    primaryType: 'Box',
    domain: { chainId: 56, verifyingContract: '0x1111111111111111111111111111111111111111' },
    message: { items: [], ids: [] } } },
];

function hex(b) { return Buffer.from(b).toString('hex'); }
function check(a, b, what) { if (a !== b) throw new Error(`${what}: ${a} != ${b}`); }

function typedDigest(data) {
  const a = hex(sigUtil.TypedDataUtils.eip712Hash(data, sigUtil.SignTypedDataVersion.V4));
  const types = { ...data.types };
  delete types.EIP712Domain;
  const b = ethers.TypedDataEncoder.hash(data.domain, types, data.message).slice(2);
  check(a, b, 'eth-sig-util vs ethers digest');
  return a;
}

const out = [];
let n = 0;
for (const c of signCases) {
  const digest = typedDigest(c.data);
  const sig = sigUtil.signTypedData({ privateKey: key, data: c.data, version: sigUtil.SignTypedDataVersion.V4 }).slice(2);
  const req = EthSignRequest.constructETHRequest(Buffer.from(JSON.stringify(c.data), 'utf8'), DataType.typedData,
    "m/44'/60'/0'/0/0", xfp, '9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcc' + String(n++).padStart(2, '0'), undefined, ME);
  out.push(`sign ${c.name} ${req.toCBOR().toString('hex')} ${digest} ${sig}`);
}
for (const m of messages) {
  const msgHex = hex(Buffer.from(m.text, 'utf8'));
  const digest = hex(hashPersonalMessage(Buffer.from(msgHex, 'hex')));
  check(digest, ethers.hashMessage(Buffer.from(msgHex, 'hex')).slice(2), 'personal digest');
  const sig = sigUtil.personalSign({ privateKey: key, data: '0x' + msgHex }).slice(2);
  // eth-qr-keyring: Buffer.from(remove0x(message), 'hex'), DataType.personalMessage.
  const req = EthSignRequest.constructETHRequest(Buffer.from(msgHex, 'hex'), DataType.personalMessage,
    "m/44'/60'/0'/0/0", xfp, '9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcc' + String(n++).padStart(2, '0'), undefined, ME);
  out.push(`sign ${m.name} ${req.toCBOR().toString('hex')} ${digest} ${sig}`);
}
for (const c of hashCases) {
  out.push(`hash ${c.name} ${hex(Buffer.from(JSON.stringify(c.data), 'utf8'))} ${typedDigest(c.data)}`);
}
console.log(out.join('\n'));
