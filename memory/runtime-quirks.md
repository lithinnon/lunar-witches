# Runtime, Power & Flake Quirks (`lunar-qualia`)

- **Updated:** 2026-12-28
- **Scope:** project
- **Tags:** reduced-motion, dconf, portal, gnome, battery-reduced-motion, antigravity, electron, fuses, node-options, codeberg, bootvine, flake

Verified non-obvious invariants and decisions for `lunar-witches`:

- **GNOME 50 / XDG Portal `reduced-motion` (`battery-reduced-motion`):**
  - `org.freedesktop.portal.Settings` (`org.freedesktop.appearance reduced-motion`) is driven by `/org/gnome/desktop/a11y/interface/reduced-motion` (`'reduce'` / `'no-preference'`), **not** `/org/gnome/desktop/interface/enable-animations` (which only controls GTK widget animations).
  - Never hardcode `enable-animations` or `a11y/interface/reduced-motion` in `dconf.settings` (`modules/users/nnon/niri/theming.nix`), or `home-manager` activation will fight `battery-reduced-motion.service`.
- **Antigravity App (`antigravity-app`) battery CSS guard:**
  - User consciously keeps `modules/suites/ai/scripts/antigravity-battery-guard.cjs` (`NODE_OPTIONS=--require=<path>` single-token prefix, self-stripping before child spawns; zero `app.asar` patch) acknowledging the Section 6 ToS gray area.
  - Depends on upstream Electron fuse `EnableNodeOptionsEnvironmentVariable: 1`; if an `antigravity-flake` bump flips that fuse to `0`, the guard stops loading silently and OS-level `battery-reduced-motion` becomes the fallback.
- **Codeberg flake inputs (`bootvine`):**
  - Prefer `https://codeberg.org/<owner>/<repo>/archive/<branch>.tar.gz` over `git+https://codeberg.org/...` — avoids Codeberg git smart-HTTP `504` failures while Nix still locks commit + `narHash` via Forgejo's immutable `Link` header.
