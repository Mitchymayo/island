---
title: "Island must survive a panic instead of aborting, because the panel's web process can restart mid-answer"
author: Mitchell
date: 2026-12-24
branch: halo-features
cost: { minutes: 89, tokens: 991871 }
id: l-e4c52857
scope: repo
status: active
src: agent
touches:
  - src-tauri/Cargo.toml
---

## Decided
Release builds unwind on panic instead of aborting. When macOS restarts the panel's web process while the app is still answering one of its requests, the web view library panics. With abort, that closed the whole app. With unwind, the app keeps running and the panel comes back.

## Tried and ruled out
Keeping abort for the smaller binary: in the test VM the app died after 53 forced restarts of the panel's web process. With unwind it survived 94.

## Watch out
Older builds have the same weakness, so an Island that vanishes without a clear cause may be this.
Sign test builds ad hoc. Signing with another app's certificate made macOS ask repeatedly for a keychain key. Ad-hoc signing means macOS may ask for permissions again after a rebuild.

In the code: `panic = "unwind"` under the release profile in `src-tauri/Cargo.toml`; the panic was in wry's `url_scheme_handler` ("panic in a function that cannot unwind").
