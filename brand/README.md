# Bunker brand

Bunker is an air-gapped cold signer for BNB Smart Chain. The idea behind the
brand: your keys are bunkered, sealed offline behind a blast door, and
transactions pass through a slot in that door as QR codes.

Everything here is original work under the repository's Apache-2.0 licence.
No fonts, stock art or icon packs are used: the wordmark is drawn as paths
and the preview uses the system font stack. Nothing third-party needs a
NOTICE entry.

- `svg/`: the sources. Each file becomes one Android VectorDrawable.
- `concepts/`: the three mark concepts (A was chosen).
- `tools/build.py`: SVG to VectorDrawable, plus `preview.html`.
  `--check` renders every drawable back to SVG and diffs it against its
  source.
- `tools/render-preview.sh`: renders `preview.html` to `preview.png` with
  headless Chromium.
- `preview.html` and `preview.png`: the brand sheet.

```sh
python3 brand/tools/build.py --check && brand/tools/render-preview.sh
```

Edit the SVG, never the generated XML. The converter accepts only `<path>`
(fill, fill-rule, stroke, stroke-width, linecap, linejoin) and `<g>` with
`translate(x,y) scale(s)`. That keeps the source and the drawable identical.

## The mark

A concrete arch holding a round blast door. The door hangs on two hinges and
has a slot. It is one colour, and the gaps are cut-outs.

Why concept A (the portal) won:

- The arch says bunker and the round door says vault. Together they read as
  "a hardened door", not just "a safe".
- The slot is the product: the only way in or out is a QR code through the
  door.
- It is one colour with cut-outs, so the Android 13 themed icon uses the same
  geometry, and it survives the circle, squircle and rounded-square masks.
- The silhouette is a flat-based arch, which keeps clear of BNB Chain's
  rotated-square marks.

Rejected: B, the vault wheel, reads as a generic safe, its spokes clog at
48 px, and it has no slot. C, the pillbox, reads as a mailbox or helmet at
48 px, and its slab breaks the safe zone.

The two hinges are there on purpose. Without them, a disc with a bar reads
as a "no entry" sign. The hinges and the off-centre slot make it a door.

### Geometry (108-unit launcher grid)

| Part | Shape |
|---|---|
| Arch | x 30 to 78, semicircle r 24 centred at (54, 48), flat base at y 76 |
| Door gap | circle r 17 at (54, 50) |
| Door | circle r 13 at (54, 50) |
| Slot | 16 × 5, x 47 to 63 (off-centre toward the latch side) |
| Hinges | 9 × 6 at x 36, y 39 and y 55, bridging the gap |

In the launcher foreground the mark is scaled 0.86 and centred: 41 × 45 dp.
Its farthest point is 30.1 dp from the centre, inside the 33 dp safe radius.

### Clear space and minimum size

- Clear space: the door diameter (r 13 × 2, about half the mark's width) on
  every side. In the lockup, the gap between mark and wordmark is 16 units at
  a cap height of 40.
- Minimum size: mark 16 px tall; lockup 24 px tall. Below 16 px the hinges
  and slot merge into a blob, so don't use the mark that small.

### Do

- Yellow mark on near-black (`bunker_background`), or near-black on yellow.
- Use the white wordmark on dark surfaces, and the near-black one on yellow.
- Keep the door slot open: cut it out, never fill it with another colour.

### Don't

- Don't rotate the mark, put it in a diamond, or add rotated squares. Nothing
  may look like the BNB / BNB Chain logo or a Binance product.
- No "official", "BNB Chain wallet", "by Binance" or similar wording. Bunker
  is independent and not affiliated with BNB Chain.
- Don't add gradients, outlines, glows or drop shadows to the mark.
- Don't recolour the mark with Error or Ok. Status colours belong to the
  air-gap icons.
- Don't set the wordmark in a font. Use the paths.

## Wordmark

"BUNKER" in geometric stencil capitals drawn as paths: cap height 40, stroke
8, and 3-unit stencil gaps. In B, K, E and R the gap separates the stem from
the rest of the letter, so the cuts fall on the same side and set a steady
rhythm. U is cut at the bottom centre, and N where the diagonal meets each
stem. The
wordmark is 204 × 40. The horizontal lockup is 268 × 52 (mark 48 × 52, gap 16,
wordmark set 6 below the mark's top).

## Palette

These are the same values as `ui/Tokens.kt`. The `bunker_*` colour resources in
`values/colors.xml` mirror them for drawables.

| Hex | Resource | Token | Use |
|---|---|---|---|
| `#F0B90B` | `bunker_yellow` | `Tokens.Yellow` | Mark, doors, primary actions |
| `#C99A09` | `bunker_yellow_pressed` | `Tokens.YellowPressed` | Pressed state, open door leaf |
| `#3A3016` | `bunker_yellow_muted` | `Tokens.YellowMuted` | Yellow container |
| `#0B0E11` | `bunker_background` | `Tokens.Background` | Page, icon background, cut-outs |
| `#14181D` | `bunker_surface` | `Tokens.Surface` | Cards, banners |
| `#1E2329` | `bunker_surface_raised` | `Tokens.SurfaceRaised` | Earth mounds in illustrations |
| `#2B3139` | `bunker_outline` | `Tokens.Outline` | Ground line, borders |
| `#FFFFFF` | `bunker_white` | `Tokens.Text` | Wordmark, QR cards |
| `#9AA0A8` | `bunker_text_muted` | `Tokens.TextMuted` | Secondary text |
| `#F6465D` | `bunker_error` | `Tokens.Error` | Exposed state, Wipe |
| `#3B1A20` | `bunker_error_container` | `Tokens.ErrorContainer` | Warning banner fill |
| `#2EBD85` | `bunker_ok` | `Tokens.Ok` | Bunkered check |

No new Kotlin tokens were needed: the illustrations are drawables and take
their colours from the `bunker_*` resources. `Tokens.Divider` (the hairline
between rows) is `Tokens.Outline`.

## Shape, type and density

Also in `ui/Tokens.kt`. The layout follows a dense list style: a top bar, flat
rows separated by hairlines, a bottom bar with three tabs (Key sets, Scan,
Settings). Nothing is boxed in rounded cards.

- Corners: square. `BunkerShapes.Square` (0 dp) for rows, sections,
  banners, buttons, text fields, dialogs and the camera frame;
  `BunkerShapes.Small` (2 dp) only for keyboard keys and chips. Material's
  own shape slots are all square, and `ui/Controls.kt` wraps Button,
  OutlinedButton and TextButton, whose pill shape does not come from the
  theme. No other file makes a corner shape. The launcher icon and the
  illustrations keep their own geometry.
- Type (system font stack, no bundled fonts): titles 30 / 24 / 21 / 17 sp,
  labels 16 / 14 / 12, body 16 / 14 / 12.
- Spacing: 16 dp side gutter, 14 dp row padding, 56 dp top bar, 64 dp bottom
  bar, 48 dp buttons and touch targets, 1 dp hairlines.

## Voice and tone

Short, flat and factual, like a bunker log. The metaphor names states, and
it never promises what the code does not measure. "Sealed" means exactly
what `AirGap.kt` reads: airplane mode on, Wi-Fi, Bluetooth and NFC off. No
exclamation marks, no "military-grade", no "unhackable".

| Screen | Line |
|---|---|
| Top bar, air-gap OK | **Sealed** (green chip): airplane mode on; Wi-Fi, Bluetooth and NFC off. |
| Top bar, air-gap warning | **Exposed** (red chip), and on Key sets the banner: **Exposed: Wi-Fi is on.** Turn on airplane mode and switch off every radio before using a seed. (Name each radio the check found.) |
| Onboarding / empty | Your keys stay bunkered. The recovery phrase never leaves this phone. |
| Scan | Pass the transaction through the slot. |
| Review | Check what goes out. Nothing here comes from the hot wallet's description. |
| Signed | Signed. Hand it back. |
| Wipe | Wipe demolishes the bunker. The recovery phrase is deleted from this phone; only your written backup can restore it. |
| Token list import | A signed list came through the slot. Check the number and date before letting it in. |

## Asset inventory

Drawables are in `android/src/main/res/drawable/` and are generated from
`brand/svg/`.

| Drawable | Size (dp) | Used in |
|---|---|---|
| `ic_launcher_foreground` / `_background` / `_monochrome` | 108 | Adaptive launcher icon (`mipmap-anydpi-v26/ic_launcher.xml`), including the Android 13 themed icon |
| `bunker_mark` | 48 × 52 | Settings, About (40 dp tall) |
| `bunker_wordmark` | 204 × 40 | Not used yet (white; tint for other colours) |
| `bunker_lockup` | 268 × 52 | Key set ready screen, 24 dp tall |
| `bunker_splash_icon` | 240 | `windowSplashScreenAnimatedIcon` in `values-v31/themes.xml`, on `bunker_background` |
| `bunker_ic_sealed` | 24 | Top bar air-gap chip (16 dp) and `AirGapBanner` icon, OK state |
| `bunker_ic_exposed` | 24 | Top bar air-gap chip (16 dp) and `AirGapBanner` icon, warning state |
| `bunker_header_sealed` | 240 × 140 | Not used since the key-set list replaced the single-wallet home |
| `bunker_header_exposed` | 240 × 140 | Not used since the key-set list replaced the single-wallet home |
| `bunker_keys_bunkered` | 240 × 160 | Empty Key sets list (96 dp), SetupDone (96 × 64 beside the text) |
| `bunker_scan` | 240 × 160 | Scan screen, 96 × 64 beside the text above the camera |
| `bunker_signed` | 240 × 160 | Signed screen, 96 × 64 beside the text above the signature QR |
| `bunker_wipe` | 240 × 160 | Wipe and Delete key set confirmation screens (96 dp) |

Illustrations are drawn with `Image(painterResource(...))` at a fixed height,
never as a tinted `Icon`, and stay small so the review screen and the QR
codes keep the space. The review screen has none.

The 24 dp icons have their own simplified geometry. Do not scale the headers
down to 24 dp. The sealed and exposed icons differ in silhouette (shut door
vs open doorway with waves), not only in colour, so they still work when
tinted with one colour.
