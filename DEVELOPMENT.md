# SeerrCtrl for Linux phones: development

Building, testing and the test hooks. What the app does and how to install it: [README.md](README.md).

## Build

```sh
scripts/make-sysroot.sh                          # once: the phone's libraries (Alpine aarch64)
scripts/build-phone.sh --release                 # cross-build for the phone
PHONE=user@172.16.42.1 scripts/install-phone.sh  # build and install into the phone's ~/.local
scripts/make-release.sh                          # the release tarball
cargo run                                        # run on this computer for testing
```

Translations come from the Android app's strings: `python3 -I scripts/i18n.py table . <SeerrCtrl>/app/src/main/res`
(with `data/i18n/manual-*.json` for the few strings only this version has).

## Test hooks

Test and debug hooks exist only in builds with the `testhooks` cargo feature, which is off by default
and never used by `scripts/build-phone.sh --release` or `scripts/make-release.sh`:
`scripts/build-phone.sh --profile phonetest --features testhooks`, `cargo test --features testhooks`.
Release binaries contain none of them.

For checking screens on a device: `SEERRCTRL_TEST=1` runs a test instance with its own app id
(`com.vknxworks.SeerrCtrl.Test`) that keeps its sign-in in a file in its data folder instead of the
keyring (use it with temporary `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME`);
`SEERRCTRL_TAB=discover|search|requests|issues|more` and `SEERRCTRL_PAGE=you|settings|admin|users|…`
open a screen directly. `scripts/make-icon.py <SeerrCtrl>/app/src/main/res/ data/icons/com.vknxworks.SeerrCtrl.png night`
makes the app icon from the Android launcher icon.
