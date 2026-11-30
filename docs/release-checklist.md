# Before a version tag

Screenshot tests draw fake cameras and fixed data. They cannot see a preview
misbehave under a finger, a QR code a phone cannot read, or a prompt that
sticks. This list is done by hand, on a real phone, on a release candidate
(`vX.Y.Z-rc1`), before `vX.Y.Z` is tagged. Write the phone model and Android
version beside each run.

A failed line means no release until it is fixed and the list is run again.

## Install

- [ ] The rc APK verifies as in README "Verify a release" and installs over
      the previous release without uninstalling.
- [ ] Key sets from the previous release are still there and unlock.

## Every screen, by hand

- [ ] Key sets, a key set's page, Connect, Scan, Settings, Event log, Setup
      and use: scroll each to the end and back; drag in every direction;
      nothing is cut, overlaps, or stops responding.
- [ ] Scan: the camera picture stays whole and inside its frame while the
      page is dragged. Same on the Banana Split restore scan.
- [ ] Largest font size and smallest display size: every button reachable,
      every QR code shown whole.
- [ ] The app stays in portrait when the phone is turned.

## Keys

- [ ] Create a 24-word key set, confirm the words, check the backup.
- [ ] Create a SLIP-39 key set; restore one from shares.
- [ ] Import a phrase; a second import of the same phrase is refused.
- [ ] Rename and delete a key set; wipe everything.
- [ ] Leave the app while a phrase is shown: it is covered on return.

## Pairing and signing

- [ ] Whole key set code pairs with MetaMask or Rabby.
- [ ] One-address code pairs with a site using the companion SDK, read by a
      laptop webcam.
- [ ] A BNB transfer, a token transfer, an approval and a PancakeSwap swap:
      each review matches the request, each signature is accepted and mined
      on testnet.
- [ ] A multi-part (animated) request scans.
- [ ] A contract call with no descriptor is refused, and Back leaves no
      request behind.
- [ ] A testnet request with Testnet off offers the switch and reviews again.
- [ ] Cancel the unlock prompt on Approve: nothing is signed, nothing sticks.

## Badge and event log

- [ ] Fresh install by cable (USB debugging on), no key set yet: red while
      it is on, green once it is off, and the log entry is not flagged.
- [ ] With a key set stored, USB debugging or a radio on: red, and once off,
      yellow WAS EXPOSED with a flagged entry.
- [ ] Turn Wi-Fi on with Bunker open: red EXPOSED, and an entry. Off again:
      yellow WAS EXPOSED, and an entry.
- [ ] USB debugging on: red EXPOSED while it is on.
- [ ] With Wi-Fi on: Add key set, Show recovery phrase and Approve each stop
      at the warning. Cancel and Back leave nothing done. "exposed" in small
      letters is refused; EXPOSED goes on and writes "Warning overridden".
      Turning Wi-Fi off while the warning is up offers a plain Continue.
- [ ] "I have seen these" clears the flags and writes an entry; the badge
      stays yellow.
- [ ] Each of these leaves an entry: key set stored, renamed, deleted;
      phrase shown; backup checked; signed (with its hash); refused;
      rejected by the button and by the Back gesture; failed unlock;
      Testnet changed; wipe.
- [ ] Force-stop Bunker and reopen: the log still verifies.
- [ ] Clear the log with an unacknowledged exposure: the flag carries over.

## After

- [ ] Note what was not run and why, in the release notes.
