# Phase 3 — Ecosystem (Full-Template Themes + Sharing)

**Date:** 2026-06-17
**Status:** Designed, not started (build after Phase 2)
**Parent:** `2026-06-17-startup-loading-bar-overview.md`

---

## Goal

Open the theming system all the way up (**Level 3**): themes can fully restructure
the visual — not just restyle the segmented pill, but replace it entirely (radial
loaders, vertical stacks, particle systems, custom layouts). Then make themes
**shareable** so a community can create, distribute, and remix them. This is what
turns the tool into something many people enjoy.

---

## In scope

- **Full-template / plugin themes:** a theme controls layout + structure, not just
  skin params.
- A **stable, documented theme API/SDK** for authors.
- **Sandboxing & safety** for third-party theme code.
- **Import / export / sharing** of themes (and their customizations).
- Author tooling: a starter template + local dev/preview workflow + docs.

## Out of scope (possible future)

- A hosted online theme marketplace/registry with accounts, ratings, auto-update.
  (Phase 3 enables file-based sharing; a storefront is a separate future project.)

---

## 3. Full-template theme model

Phase 2's theme contract is extended so a theme can:
- **Own the layout** — receive the structured Monitor state (expected apps,
  per-app status, progress, settle state, elapsed) and render *anything*: a ring,
  a vertical list, orbiting particles, a custom canvas/WebGL scene.
- Still declare **customizable params** (Phase 2 mechanism reused) so even
  full-template themes are user-tweakable.
- Declare a **capabilities/permissions** list (e.g., needs animation frame loop;
  no network, no filesystem — see §5).

The data contract the host guarantees to themes (the "theme API"):
- current expected-app list with icon + name + status (pending/loading/done/
  already-done)
- aggregate progress + settle signal + ready/elapsed
- resolved param values + theme assets
- lifecycle hooks: `onInit`, `onAppLaunched`, `onProgress`, `onSettling`,
  `onReady`, `onDismiss`.

> Built-in themes from Phases 1–2 should be re-expressible on this API as the
> dogfood/reference implementations.

---

## 4. Theme API / SDK for authors

- **Documented, versioned API** (the §3 contract) with a compatibility policy.
- **Starter template** scaffolding a valid theme bundle.
- **Local dev workflow:** load an unpacked theme from a folder + the looping
  simulated-startup preview from Phase 2 for fast iteration.
- Authoring docs + examples (port a couple of built-ins as worked examples).

---

## 5. Sandboxing & safety (critical for shareable code)

Third-party theme code runs on the user's machine, so it must be contained:
- Themes render inside the **WebView2 sandbox**; the host exposes **only** the
  read-only theme-data API — **no Node/Rust/system access, no filesystem, no
  network** by default.
- Validate manifests and **declared capabilities** on import; warn the user about
  anything beyond pure rendering.
- Resource guards (frame-budget / runaway-loop protection) so a bad theme can't
  tank performance — especially important given the lightweight promise.
- Themes are data+sandboxed-script, never native plugins.

---

## 6. Import / export / sharing

- **Export:** package a theme (+ optionally the user's customized param values)
  into a single portable file (e.g., a `.slbtheme` zip with manifest, assets,
  render bundle).
- **Import:** drag-and-drop / file-open → validate → sandbox-check → add to the
  Phase 2 gallery.
- Shareable via any channel (Discord, forums, GitHub) — no central server needed.
- Clear versioning + a "made for app version X" compatibility check on import.

---

## 7. Architecture changes from Phase 2

- Theme loader generalized from "skin + params" to "sandboxed render module +
  data API."
- New **packaging/import/export** subsystem + manifest/capability validator.
- Harden the host↔theme boundary (the security surface introduced here).
- Core Detector/Monitor still largely unchanged; the structured state they emit
  becomes the **public theme API** — so stabilize that contract here.

---

## 8. Testing strategy

- **Theme API contract tests:** golden structured-state fixtures; assert the API
  shape stays stable across versions.
- **Sandbox/security tests:** attempt forbidden actions (network, filesystem,
  escaping the data API) from a test theme and assert they're blocked; runaway-
  loop/frame-budget guard triggers.
- **Packaging:** export → import round-trip preserves theme + params; corrupt /
  malicious / wrong-version packages are rejected gracefully.
- **Reference themes:** the ported built-ins pass the full event/render suite via
  the public API (proves the API is sufficient).
- **Manual:** author a new full-template theme end-to-end using only the SDK +
  docs (dogfood the author experience).

---

## 9. Phase 3 done =

Someone authors a totally custom theme (say, a glowing radial loader) using the
documented SDK, exports it to a file, sends it to a friend, who imports it safely
in two clicks and sees it on next login. Themes are now an ecosystem.

---

## 10. On-ramp idea: Theme FX (captured 2026-06-25)

A natural first step toward this phase's "themes own their own render" vision,
surfaced while building the **Animated Themeable Fill**
(`2026-06-25-animated-themeable-fill-design.md`). That feature renders the bar's
bright **leading edge** through an isolated, swappable seam — the hook for richer
per-theme effects later.

**The vision:** each theme gives its leading edge (and eventually the whole fill)
a bespoke, dramatic look — **electric zaps, lava / molten slag, purple arcane
energy, dark shadows**, particle systems. Implemented behind a **theme effect API**
that swaps the edge/fill renderer per theme.

**Key constraints to design for when we build it:**
- **Boot-vs-preview performance split:** rich/expensive effects in the Control
  Center *preview* (runs later, idle machine); tasteful + cheap on the *real boot
  bar* (runs during the logon storm — must stay lightweight). Graceful fallback.
- **Mostly procedural, minimal art:** zaps = generated SVG/canvas paths; lava =
  animated noise gradient + ember glow; arcane = particles + blur + drifting
  runes; shadows = animated blur/darkening. At most a single small texture per
  effect; aim for zero author-supplied art to start.
- Reuses the Phase-3 manifest/capability machinery (declared effect + its
  permissions/perf budget).
