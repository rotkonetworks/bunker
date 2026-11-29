# Bunker companion SDK

Lets a website use a Bunker phone as its wallet, with no browser extension.
The page shows a QR code, the phone shows what it is being asked to sign, and
the page reads the signature back with its camera. It speaks the same
ERC-4527 messages MetaMask and Rabby exchange with Bunker.

Two parts:

- `rust/companion` (`bunker_companion`): pairing, sign requests, signature
  checks, UR and QR coding. No secrets and no randomness. Compiled to
  WebAssembly for the browser; usable from Rust directly.
- `sdk/src/index.ts`: browser glue. Draws QR codes on a canvas, runs the
  camera, and offers an EIP-1193 provider (`BunkerProvider`) so wallet code
  written for injected wallets works unchanged.

## What the page holds, and what it checks

The page holds the paired account's public key (m/44'/60'/0'), from which it
derives addresses. It cannot sign. Before a signed transaction is returned
the companion checks that the phone's answer carries the request's id, is a
low-s EIP-155 signature for the request's chain, and recovers to the paired
address over the exact transaction that was requested. Anything else is
refused and nothing is sent.

Bunker shows and signs only what it can decode. A call to a contract it has
no descriptor for is refused on the phone; the SDK cannot change that.

## Build

    ./build.sh        # needs wasm-pack and the wasm32-unknown-unknown target

writes `sdk/wasm/` (about 510 kB, 210 kB gzipped; load it only when someone
picks Bunker).

## Use

```ts
import { BunkerProvider, scan, play, cancelled } from 'bunker-companion'

const bunker = new BunkerProvider({
  chainId: 97,                                   // 56 or 97, nothing else
  rpc: (method, params) => myJsonRpc(method, params),
  ui: {
    // open a dialog with a <video>, resolve with the scanned bytes
    pair: () => scan(video, 'pairing', { signal }),
    // show session.request with play(canvas, session.request), then scan the
    // phone's answer and return the bytes. session.check(bytes) throws with
    // the reason if they are not the right signature, so the dialog can say
    // so and keep scanning; the provider checks again before sending.
    sign: session => scan(video, 'signature', { signal }),
  },
})

const [address] = await bunker.request({ method: 'eth_requestAccounts' })   // pairs once, then remembered
const hash = await bunker.request({ method: 'eth_sendTransaction', params: [{ to, value, data }] })
```

Close a dialog by rejecting with `cancelled()` (EIP-1193 code 4001).
Transactions are legacy EIP-155 with the node's gas price; nonce, gas limit
and gas price are read through `rpc` unless given. EIP-1559 fee fields
(`maxFeePerGas`, `maxPriorityFeePerGas`) are ignored. A transaction that
names another chain, or carries data that is not whole bytes of hex, is
refused. The camera needs https or
localhost.

Supported requests: `eth_requestAccounts`, `eth_accounts`, `eth_chainId`,
`eth_sendTransaction`, `wallet_switchEthereumChain` (to its own chain only).
Typed data and personal messages are not built yet.

## Testing without a phone

    cd rust && cargo test -p bunker_companion

runs the companion against `bunker_core`: pairing, requests the core reviews
and signs, wrong signatures, and QR codes drawn and read back.

    cargo run -p bunker_companion --example phone -- pair
    cargo run -p bunker_companion --example phone -- sign --testnet <ur:eth-sign-request/...>

is a stand-in phone on a public test phrase, for driving a site end to end.
See the example's header for `--unreviewed` and why the app has no such thing.
