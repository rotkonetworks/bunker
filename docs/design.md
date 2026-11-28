# Bunker design language

The Android app follows the website, bunker.rotko.net (repository
`bunker.rotko.net`: `uno.config.ts`, `src/styles.css`, `src/components/`).
This file records the site's design language and how each part maps onto the
app. The single source of the values is
`android/src/main/java/net/rotko/bunker/ui/Tokens.kt`; components live in
`ui/Components.kt` and `ui/Controls.kt`.

## The idea

A bunker log printed on concrete and steel. It uses near-black ink, BNB
yellow for anything you act on, and warm "paper" text. Corners are square,
lines are hard, and hazard tape marks a threshold. Decoration is cheap and
quiet: concrete specks and bolt heads. It never uses gradients on content,
glows or rounded boxes.

## Palette

| Token (`Tokens.kt`) | Site name | Hex | Use |
|---|---|---|---|
| `Ink` | `--ink` | `#0B0E11` | Page background; text on yellow, red and green fills |
| `Concrete` | `--ink2` | `#14181D` | Page headers and the top of a review, with specks |
| `Plate` | `--ink3` | `#1E242B` | Steel plates, keyboard keys, word grid cells |
| `Line` | `--line` | `#2E353D` | Hairlines (1 dp) and rules (2 dp) |
| `Bolt` | plate `::before` | `#4A525C` | Bolt heads in a plate's top corners |
| `Yellow` | `--bnb` | `#F0B90B` | Primary buttons, kickers, amounts, focus, QR brackets |
| `YellowShadow` | `.btn-primary` shadow | `#6B5200` | Hard offset shadow under primary buttons |
| `CautionContainer` | (new) | `#2A2410` | Fill of a yellow caution callout; the selected word slot |
| `Text` | `--paper` | `#F3EFE4` | Body text. Never pure white |
| `TextMuted` | `--muted` | `#C8C2B4` | Secondary text, field labels |
| `TextDisabled` | (new) | `#6B7079` | Disabled keys and buttons only |
| `Danger` | `--danger` | `#FF6B7D` | Exposed, refusals, Wipe, warnings |
| `DangerContainer` | `.warn` background | `#3A1219` | Fill of a danger callout |
| `OnDangerContainer` | `.warn` colour | `#FFD5DB` | Text in a danger callout |
| `Ok` | `--ok` | `#5BD68A` | Sealed |
| `QrPaper` | (none) | `#FFFFFF` | The QR quiet zone. Always pure white |

The brand drawables (`bunker_*`, `values/colors.xml`, `brand/svg/`) keep their
own palette (brand/README.md), as the site's brand SVGs do.

### Contrast (WCAG 2.x)

| Pair | Ratio | Level |
|---|---|---|
| Text on Ink / Concrete / Plate | 16.8 / 15.5 / 13.6 | AAA |
| TextMuted on Ink / Concrete / Plate | 10.9 / 10.0 / 8.8 | AAA |
| Yellow on Ink | 10.7 | AAA |
| Ink on Yellow (buttons, chips) | 10.7 | AAA |
| Danger on Ink | 7.1 | AAA |
| Ink on Danger (danger button, testnet strip) | 7.1 | AAA |
| Ok on Ink, Ink on Ok | 10.5 | AAA |
| OnDangerContainer on DangerContainer | 12.3 | AAA |
| Danger on DangerContainer (callout titles) | 6.0 | AA (bold, large-ish) |
| Text on CautionContainer | 13.5 | AAA |

The old testnet banner (white on `#F6465D`, 3.5:1) failed AA. It is now ink on
Danger, at 7.1:1.

## Type

The fonts are bundled in `res/font`, under SIL OFL 1.1 (see NOTICE):

- **Atkinson Hyperlegible** (400, 700) is used for all UI text. It has only
  those two weights, so the app uses regular and bold only, never medium or
  semibold.
- **JetBrains Mono** (400, 700) is used for addresses, hashes, fingerprints,
  kickers, field labels, chips and keyboard keys. These are the site's
  `font-mono` roles.
- **Big Shoulders Stencil Display** (900) is used for one hero line at most per
  screen, in capitals and yellow. The site uses it the same way, for its hero
  line only. It appears on the empty Key sets list ("YOUR KEYS STAY
  BUNKERED.") and on the Signed screen ("SIGNED."). The BUNKER wordmark is
  never set in a font; it is the `bunker_wordmark` and `bunker_lockup` paths.

The scale is in sp, so it follows the system font size:

| Style | Font | Size | Use |
|---|---|---|---|
| displayLarge / Medium | Stencil 900 | 56 / 44, leading 0.95 | Hero lines |
| headlineLarge | Atkinson bold | 32, leading 1.15, tracking -0.01 em | Review action title |
| headlineMedium | Atkinson bold | 28 | Page header titles; amounts |
| headlineSmall | Atkinson bold | 24 | Empty-state titles |
| titleLarge / Medium / Small | Atkinson bold | 20 / 18 / 16 | Top bar, row titles, callout titles |
| bodyLarge / Medium / Small | Atkinson | 17 / 15 / 13, leading 1.45 | Text |
| labelLarge | Atkinson bold | 17 | Button labels |
| labelMedium / Small | Mono bold | 13 / 12, tracking 0.08 / 0.06 em, capitals | Kickers, field labels, chips |
| MonoStyles.Large / Medium / Small | Mono | 17 / 15 / 13 | Values |

## Spacing, lines, corners

- The spacing is on a 4 dp grid: `Dimens.S1` to `S10` (4 to 40 dp). Pages
  have a 16 dp gutter, and sections are 32 dp apart.
- Lines are 1 dp hairlines between list rows. 2 dp rules sit under the top bar
  (the site's nav border), above the bottom bar, under page headers and
  section kickers, and around plates and buttons.
- Every corner is square (`BunkerShapes.Square`, 0 dp). That covers buttons,
  chips, keys, fields, the switch, the progress bar and dialogs. Material's
  pill-shaped buttons and switch are replaced.
- Touch targets are at least 48 dp. Buttons are 52 dp (the site's 3.25 rem),
  and Approve and Reject are 60 dp. Keyboard keys and word slots are 48 dp
  tall. Ten keys
  across leave a letter key about 36 dp wide on a 412 dp phone, which the
  height partly makes up for.

## Site elements and their app equivalents

| Site | App |
|---|---|
| `.nav`: lockup left, CTA right, 2 px bottom border | `TopBar`: on a tab's first screen the lockup, otherwise Back and a title; the air-gap badge on the right; 2 dp rule |
| `.badge`: mono capitals in a 2 px yellow frame | `AirGapChip`: SEALED (green) or EXPOSED (red) with the brand icon |
| `.kicker`: bar, then mono capitals in yellow | `Kicker`, `SectionHeader`, the top line of `PageHeader` |
| Section: kicker, h2, `.lead` | `PageHeader(kicker, title, lead)` on concrete, edge to edge |
| `.concrete` | `Modifier.concrete()`: Concrete with two speck grids and a darkening toward the bottom |
| `.hazard` | `HazardStripe`: 12 dp of 45-degree bands. It marks a threshold: before Approve, and at the top of Wipe and Delete (red) |
| `.btn-primary` (yellow, 5 px hard shadow, sinks on press) | `Button`: yellow, ink label, 4 dp `YellowShadow`, sinks 2 dp when pressed |
| `.btn-ghost` | `OutlinedButton`: 2 dp yellow border, paper label |
| (none) | `DangerButton`, `DangerOutlinedButton`: the same shapes in red |
| `.plate` with bolt heads | `Plate`: the signing-with block, the hidden-words panel, About |
| `.chip-yes` / `-wip` / `-no` / `-plain` | `Chip` with tones `Ok`, `Caution`, `Danger`, `Neutral`, plus `Outline` for neutral metadata such as "24 WORDS" |
| `.warn`: deep red, 5 px left bar | `Callout(Danger)`; `Callout(Caution)` uses a yellow bar, as in `.warn-list` |
| Phone mock `dl` | `InfoRow` (label left, value right) |
| `.step::before` (yellow 01) | The yellow mono numbers in `WordGrid` |
| Cards versus flat rows | Lists (key sets, addresses, settings) are flat rows between hairlines, like the site's FAQ and table. Only a block that belongs together becomes a plate |

## The review screen

From top to bottom:

1. The testnet hazard stripe and callout (chain 97 only).
2. The off-chain notice for typed data and messages, above the title.
3. A concrete header with the chain as the kicker, the action title at 32 sp,
   and a "Signing with" plate showing the key set name, fingerprint and
   account.
4. The warnings: a red kicker with the count, then one callout per warning.
5. "What it does": one `FieldRow` per field, in the core's order. The label
   sits above the value, in mono bold and exactly as the core wrote it. It is
   not uppercased, because a label can be an ABI or EIP-712 name. `FieldKind.ADDRESS` values and the From address are
   chunked as `0x 9F3c 2A71 e0B5 4d8C 6a1E / 7b2D ...`: five groups of four per
   line, alternating paper and muted. Every character is shown. Amounts are
   28 sp bold yellow, dropping to 20 sp past 22 characters, and are never cut.
   A value holding exactly one address ("PancakeSwap Smart Router 0x...",
   "0x... (this account)") shows the name on its own line, the address
   grouped the same way, and the note below it. Any other value is shown
   exactly as the core wrote it.
6. "More details (n)": every remaining argument, raw. The section is open on
   every new review; a tap folds it. The old screen had it always open with no
   fold, so the default is unchanged.
7. The signing hash and request id, in small mono.
8. A hazard stripe, then Reject (ghost) and Approve (primary), both 60 dp. They
   sit at the end of the scrolling content, not pinned, so the warnings and
   details are passed before Approve.

## Word entry

Import, the create-flow word check, SLIP-39 share entry (20 or 33 words), the
share check and "Check my backup" share one layout, `WordEntryPage`. It fits
412 × 915 dp with no page scrolling:

- At the top: the top bar, one line of intro, and the header. The header
  holds a 40 dp segmented word-count control, the share progress and any
  errors.
- In the middle: the slot grid, 3 columns and 36 dp rows, numbered down each
  column (1-8, 9-16, 17-24), with the number and word in mono and the active
  slot in yellow. Tapping a slot selects it. Only the grid scrolls, and only
  when it must (33 words); it brings the active slot into view.
- At the bottom, pinned above the system insets: the typed letters with
  backspace, one row of suggestions, three rows of 48 dp letter keys, and the
  action. Four suggestions show at once and the rest scroll sideways.

`ScreenshotTest` asserts that, with 24 words, slots 1 to 24, the typed letters,
four suggestions, every key row and the action all lie inside the 915 dp
window.

## Illustrations

The brand drawables are shown in their own colours, small, at most one per
screen:

- `bunker_keys_bunkered`: the empty key set list.
- `bunker_scan`: the Scan header.
- `bunker_signed`: the Signed header.
- `bunker_wipe`: Wipe and Delete.
- `bunker_lockup`: the top bar on tab roots, and About.
- `bunker_ic_sealed` / `_exposed`: the air-gap badge and banner.

The review screen has none.

## Screenshots

`FLAG_SECURE` blocks screenshots on the phone. To see the screens, render them
on the JVM instead:

```sh
./gradlew :android:testDebugUnitTest --tests '*ScreenshotTest*' -Proborazzi.record=true
# PNGs: android/build/outputs/roborazzi/
```

`ScreenshotTest` draws every main screen from fake state (`Fixtures.kt`: the
words are made-up syllables, not a seed) at 412 × 915 dp. It also has tall
`_full` variants and a 1.3× font-scale variant. CI runs the tests, which
compose every screen, but writes no images.
