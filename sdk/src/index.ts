/**
 * Bunker companion: let a website use a Bunker phone as its wallet, with no
 * browser extension. The page shows a QR code, the phone shows what it is
 * being asked to sign, and the page reads the signature back with its camera.
 *
 * Everything that touches keys, QR payloads or signatures is the Rust
 * companion compiled to WebAssembly (../wasm). This file is the browser glue:
 * drawing QR codes, running the camera, and an EIP-1193 provider so existing
 * wallet code can treat Bunker like any other wallet.
 *
 * The page never holds a secret. It holds the paired account's public key,
 * from which it derives addresses. The provider checks every signature
 * against the request it made, itself, before sending anything: the page's
 * dialog code only carries bytes and cannot skip the check.
 */
import init, { Pairing, Request, Scanner, qr_modules } from '../wasm/bunker_companion.js'

export type { Pairing, Request }

let ready: Promise<unknown> | undefined
/** fetch and start the WebAssembly module; safe to call many times */
export const load = (): Promise<unknown> => (ready ??= init())

/** read a pairing from the bytes a pairing scan returned, or ones stored earlier */
export const pairing = (hdkey: Uint8Array): Pairing => new Pairing(hdkey)

/** thrown when the person closes the dialog; the code is EIP-1193's "user rejected" */
export const cancelled = () => Object.assign(new Error('cancelled'), { code: 4001 })

// ---- QR codes on a canvas ------------------------------------------------

/** draw `text` as a QR code filling the canvas, dark on light, with its quiet zone */
export function drawQr(canvas: HTMLCanvasElement, text: string) {
  const m = qr_modules(text)
  const n = Math.round(Math.sqrt(m.length))
  const quiet = 4
  // whole pixels per module, or the edges blur and phones struggle
  const scale = Math.max(2, Math.floor(Math.min(canvas.width, canvas.height) / (n + 2 * quiet)))
  const off = Math.floor((canvas.width - n * scale) / 2)
  const c = canvas.getContext('2d')!
  c.fillStyle = '#fff'
  c.fillRect(0, 0, canvas.width, canvas.height)
  c.fillStyle = '#000'
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) if (m[y * n + x]) c.fillRect(off + x * scale, off + y * scale, scale, scale)
}

/** show a request: one still code, or its parts in a loop. returns a function that stops it */
export function play(canvas: HTMLCanvasElement, request: Request, ms = 180): () => void {
  drawQr(canvas, request.next_part())
  if (request.part_count() === 1) return () => {}
  const t = setInterval(() => drawQr(canvas, request.next_part()), ms)
  return () => clearInterval(t)
}

// ---- the camera ------------------------------------------------------------

export type ScanOptions = {
  /** abort to close the camera; the promise then rejects with `cancelled()` */
  signal?: AbortSignal
  /** distinct codes read so far (animated codes take several) */
  onProgress?: (received: number) => void
  /** a QR code is in view but it is not the one wanted */
  onWrong?: (message: string) => void
}

/**
 * Open the camera into `video` and read one Bunker message: 'pairing' for the
 * phone's account code, 'signature' for its answer to a request. Resolves
 * with the message bytes and closes the camera.
 */
export async function scan(video: HTMLVideoElement, kind: 'pairing' | 'signature', o: ScanOptions = {}): Promise<Uint8Array> {
  await load()
  if (!navigator.mediaDevices?.getUserMedia) throw new Error('this browser gives pages no camera (it needs https or localhost)')
  const stream = await navigator.mediaDevices.getUserMedia({ audio: false, video: { facingMode: 'environment', width: { ideal: 1280 }, height: { ideal: 720 } } })
  const scanner = new Scanner(kind)
  const frame = document.createElement('canvas')
  const ctx = frame.getContext('2d', { willReadFrequently: true })!
  let timer: ReturnType<typeof setTimeout> | undefined
  const close = () => { clearTimeout(timer); stream.getTracks().forEach(t => t.stop()); video.srcObject = null; scanner.free() }
  try {
    video.srcObject = stream
    video.muted = true
    video.playsInline = true
    await video.play()
    return await new Promise<Uint8Array>((resolve, reject) => {
      o.signal?.addEventListener('abort', () => reject(cancelled()), { once: true })
      if (o.signal?.aborted) return reject(cancelled())
      const tick = () => {
        const w = video.videoWidth, h = video.videoHeight
        if (w && h) {
          // enough pixels to read a dense code, few enough to do it many times a second
          const k = Math.min(1, 800 / Math.max(w, h))
          frame.width = Math.round(w * k)
          frame.height = Math.round(h * k)
          ctx.drawImage(video, 0, 0, frame.width, frame.height)
          try {
            const got = scanner.frame(ctx.getImageData(0, 0, frame.width, frame.height).data as unknown as Uint8Array, frame.width, frame.height)
            if (got >= 0) o.onProgress?.(got)
          } catch (e: any) {
            o.onWrong?.(String(e?.message ?? e))
          }
          const message = scanner.message()
          if (message) return resolve(message)
        }
        timer = setTimeout(tick, 60)
      }
      tick()
    })
  } finally {
    close()
  }
}

// ---- an EIP-1193 provider ---------------------------------------------------

export type Rpc = (method: string, params: unknown[]) => Promise<any>

/** what the page shows while the phone is asked to sign */
export type SignSession = {
  from: string
  to: string
  value: bigint
  data: string
  chainId: number
  nonce: number
  gasLimit: bigint
  gasPrice: bigint
  /** the QR codes to show (see `play`) */
  request: Request
  /**
   * Whether these scanned bytes are the right signature: throws with the
   * reason if not, so the dialog can say so and keep scanning. The provider
   * runs the same check again on whatever the dialog returns.
   */
  check(signature: Uint8Array): void
}

/** the page's part: two dialogs. reject with `cancelled()` when the person closes one */
export type Ui = {
  /** scan the phone's pairing code and resolve with its bytes (use `scan(video, 'pairing')`) */
  pair(): Promise<Uint8Array>
  /** show `session.request`, scan the phone's answer, and resolve with the scanned bytes */
  sign(session: SignSession): Promise<Uint8Array>
}

export type Options = {
  /** 56 (BNB Smart Chain) or 97 (its testnet): the only chains Bunker signs for */
  chainId: 56 | 97
  /** JSON-RPC to a node of that chain: nonces, gas and sending go through it */
  rpc: Rpc
  ui: Ui
  /** a short name for the site, carried in the request */
  origin?: string
  /** where the pairing is kept between visits; default localStorage */
  store?: { get(): string | null; set(v: string | null): void }
}

type Stored = { hdkey: string; index: number }
const hex = (b: Uint8Array) => Array.from(b, x => x.toString(16).padStart(2, '0')).join('')
/** strict: whole bytes of hex digits or nothing. a lenient parse would sign different bytes from the ones shown */
function unhex(s: string): Uint8Array {
  const h = s.replace(/^0x/i, '')
  if (!/^([0-9a-fA-F]{2})*$/.test(h)) throw Object.assign(new Error('not valid hex data'), { code: -32602 })
  return new Uint8Array((h.match(/../g) ?? []).map(x => parseInt(x, 16)))
}
const big = (v: unknown, fallback = 0n) => (v === undefined || v === null || v === '0x' ? fallback : BigInt(v as string))
const unsupported = (m: string) => Object.assign(new Error(m), { code: 4200 })

const local = (key: string): NonNullable<Options['store']> => ({
  get: () => { try { return localStorage.getItem(key) } catch { return null } },
  set: v => { try { v === null ? localStorage.removeItem(key) : localStorage.setItem(key, v) } catch { /* private mode: paired until reload */ } },
})

/**
 * Bunker as an EIP-1193 provider: eth_requestAccounts pairs (once), and
 * eth_sendTransaction builds the request, has the page show it, checks the
 * phone's answer and sends the signed transaction.
 */
export class BunkerProvider {
  readonly isBunker = true
  private paired?: { pairing: Pairing; index: number; address: string }
  private listeners = new Map<string, Set<(...a: any[]) => void>>()
  private store: NonNullable<Options['store']>

  constructor(private o: Options) {
    this.store = o.store ?? local('bunker.pairing')
  }

  on(event: string, f: (...a: any[]) => void) { (this.listeners.get(event) ?? this.listeners.set(event, new Set()).get(event)!).add(f) }
  removeListener(event: string, f: (...a: any[]) => void) { this.listeners.get(event)?.delete(f) }
  private emit(event: string, ...a: unknown[]) { this.listeners.get(event)?.forEach(f => f(...a)) }

  /** the paired wallet, restored from the store if there is one */
  private async restore() {
    if (this.paired) return this.paired
    const raw = this.store.get()
    if (!raw) return undefined
    try {
      await load()
      const s = JSON.parse(raw) as Stored
      const p = pairing(unhex(s.hdkey))
      return (this.paired = { pairing: p, index: s.index, address: p.address(s.index) })
    } catch {
      this.store.set(null)
      return undefined
    }
  }

  /** the wallet's name on the phone and its fingerprint, to show which key set this is */
  async describe() {
    const p = await this.restore()
    return p && { name: p.pairing.name(), fingerprint: p.pairing.fingerprint(), address: p.address, index: p.index, oneAddress: p.pairing.only_index() !== undefined }
  }

  /** use another address of the same wallet (Bunker shows 0 to 4). throws when the pairing is for one address only */
  async useIndex(index: number) {
    const p = await this.restore()
    if (!p) return
    const only = p.pairing.only_index()
    if (only !== undefined && only !== index) throw new Error('this pairing is for one address only; pair again to use another')
    this.paired = { pairing: p.pairing, index, address: p.pairing.address(index) }
    this.store.set(JSON.stringify({ hdkey: hex(p.pairing.hdkey()), index } satisfies Stored))
    this.emit('accountsChanged', [this.paired.address])
  }

  /** forget the pairing */
  disconnect() {
    this.paired?.pairing.free()
    this.paired = undefined
    this.store.set(null)
    this.emit('accountsChanged', [])
  }

  async request(a: { method: string; params?: any }): Promise<any> {
    switch (a.method) {
      case 'eth_chainId':
        return '0x' + this.o.chainId.toString(16)
      case 'eth_accounts': {
        const p = await this.restore()
        return p ? [p.address] : []
      }
      case 'eth_requestAccounts': {
        let p = await this.restore()
        if (!p) {
          await load()
          const bytes = await this.o.ui.pair()
          const made = pairing(bytes)
          // a single-address pairing names its own index; a whole key set starts at address 0
          const index = made.only_index() ?? 0
          p = this.paired = { pairing: made, index, address: made.address(index) }
          this.store.set(JSON.stringify({ hdkey: hex(bytes), index } satisfies Stored))
        }
        return [p.address]
      }
      case 'wallet_switchEthereumChain': {
        if (Number(a.params?.[0]?.chainId) !== this.o.chainId) throw Object.assign(new Error('Bunker is set up here for one chain'), { code: 4902 })
        return null
      }
      case 'eth_sendTransaction':
        return this.send(a.params?.[0] ?? {})
      default:
        throw unsupported(`Bunker does not do ${a.method}`)
    }
  }

  private async send(t: { from?: string; to?: string; value?: string; data?: string; gas?: string; gasPrice?: string; nonce?: string; chainId?: string | number }): Promise<string> {
    // a transaction that names another chain is refused, not quietly signed for this one
    if (t.chainId !== undefined && Number(t.chainId) !== this.o.chainId) throw Object.assign(new Error(`the transaction is for chain ${Number(t.chainId)}, not ${this.o.chainId}`), { code: 4901 })
    const p = await this.restore()
    if (!p) throw Object.assign(new Error('no Bunker wallet is paired'), { code: 4100 })
    if (t.from && t.from.toLowerCase() !== p.address.toLowerCase()) throw Object.assign(new Error('the transaction is from another address'), { code: 4100 })
    if (!t.to) throw unsupported('Bunker does not sign contract creation')
    const { rpc } = this.o
    const call = { from: p.address, to: t.to, value: t.value ?? '0x0', data: t.data ?? '0x' }
    const [nonce, gasPrice, gas] = await Promise.all([
      t.nonce ?? rpc('eth_getTransactionCount', [p.address, 'pending']),
      t.gasPrice ?? rpc('eth_gasPrice', []),
      t.gas ?? rpc('eth_estimateGas', [call]).then((g: string) => '0x' + ((BigInt(g) * 13n) / 10n).toString(16)),
    ])
    const id = crypto.getRandomValues(new Uint8Array(16))
    const tx = { nonce: Number(big(nonce)), gasPrice: big(gasPrice), gasLimit: big(gas), value: big(call.value) }
    const request = p.pairing.request(p.index, this.o.chainId, tx.nonce, tx.gasPrice.toString(), Number(tx.gasLimit), call.to, tx.value.toString(), unhex(call.data), id, this.o.origin ?? location.host, 300)
    try {
      const signature = await this.o.ui.sign({ from: p.address, to: call.to, data: call.data, chainId: this.o.chainId, ...tx, request, check: s => void request.finish(s) })
      // checked here, whatever the dialog did: nothing is sent unless this is the paired address's signature of this request
      return await rpc('eth_sendRawTransaction', [request.finish(signature)])
    } finally {
      request.free()
    }
  }
}
