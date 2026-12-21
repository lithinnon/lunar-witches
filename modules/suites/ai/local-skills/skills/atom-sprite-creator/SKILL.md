---
name: atom-sprite-creator
description: >-
  Create, iterate on, and declaratively install custom 19-state Atom mascot
  sprite skins for Google Antigravity using Gemini image generation
  (gemini-nano-banana-2.1), Pillow/NumPy procedural animation, and NixOS
  packaging in ~/lunar-witches/pkgs/antigravity-atom. Use whenever the user
  asks to make a new Atom sprite, mascot, or skin.
---

# Custom Atom Sprite Creator (Hybrid Gemini + NixOS)

Create a full **19-state** `150×120` animated Atom skin in ~3 Gemini image calls (`gemini-nano-banana-2.1`) plus local Python procedural animation, then deploy it declaratively in `~/lunar-witches`.

Reference implementation & full retrospective:
- Playbook: `~/work/atom/.atom-skin-work/README.md`
- Live template scripts: `~/work/atom/.atom-skin-work/nozomi/{gen_sheets.py,render_nozomi.py}`

---

## 1. 3-Stage Hybrid Pipeline (Do Not Generate 19 States Directly)

Never ask an image model to generate 19×30–50 frames directly—scale, palette, and pixel grids wobble between frames.

1. **Scaffold:** In `~/work/atom`, run:
   ```bash
   python3 .agents/skills/atom-skin-creator/scripts/skin_pipeline.py init <skin-id> \
     --name "<Name>" --tagline "<Tagline>" --accent "#4ade80"
   ```
2. **Stage 1 — Hero Anchor (1 API call, gate for approval):**
   - Always obtain/download an **official visual reference image** first (never generate from text-only memory—it drifts on hair, hat, eyes, and outfit details).
   - Generate `sheets/<skin-id>_hero.png` on a **100% flat solid `#FF00FF` chroma-key background** with `gemini-nano-banana-2.1` (use `GEMINI_API_KEY` from env or `~/.bashrc`; never print the key).
   - Visually inspect both the raw sheet and a chroma-extracted test via `read_file`. Back up good rolls (`_v1.png`, `_v2.png`) and wait for user approval before Stage 2.
3. **Stage 2 — Locked 2×2 Pose Sheets (2 API calls):**
   - Pass the approved `hero` image as the reference to generate two `2×2` grids on `#FF00FF` with generous empty padding between quadrants (no grid lines, no text labels):
     - `poses1`: `typing`, `thinking`, `happy`, `dance`
     - `poses2`: `angry`, `sad`, `error`, `closed`
   - Visually inspect both sheets via `read_file` before rendering.
4. **Stage 3 — Local Extraction, Animation & Pack (0 API calls):**
   - Run via `uv run --with pillow --with numpy` (NixOS has no global Pillow/NumPy/Cairo):
     - Render all 19 states → `frames/<state>/000.png, ...` + `state.json`.
     - Preview: `uv run --with pillow python3 .agents/skills/atom-skin-creator/scripts/skin_pipeline.py preview .atom-skin-work/<skin-id>`
     - Visually spot-check `preview.gif` and key `150×120` frames (`idle`, `typing`, `dance`, `angry`, `closed`).
     - Build & validate:
       ```bash
       uv run --with pillow python3 .agents/skills/atom-skin-creator/scripts/skin_pipeline.py build .atom-skin-work/<skin-id> --clean-out
       uv run --with pillow python3 .agents/skills/atom-skin-creator/scripts/skin_pipeline.py check assets/<skin-id>
       ```

---

## 2. Prompting & Extraction Rules

- **ACG / Moe Anime Style:** Avoid `"16-bit/32-bit indie game pixel art"`, `"2.5-head-tall"`, and `"clean dark 1px outlines"` (causes chubby Western proportions and harsh black outlines). Instead specify:
  - *"authentic Japanese ACG / moe anime SD chibi pixel-art style"*
  - *"sleek ~3-head-tall dainty anime SD proportions, narrower petite face with a delicate tapered anime V-chin"*
  - *"simple, minimalist, clean pixel-art anime face: clean 2-tone eyes with a single tiny white highlight dot, flat cel skin, minimal blush, tiny 2px mouth (NO complex multi-layered iris gradients, NO heavy double-eyelid creases, NO over-detailed portrait face shading that muddies at 100 px sprite scale)"*
  - *"colored/tinted dark sel-out 1px outlines, clean anime cel shading, zero anti-aliasing blur, zero drop shadow, zero text, zero UI"*
- **Interior Chroma-Key Pockets:** Border-only flood-fill misses enclosed `#FF00FF` gaps (inside halos, between twin-tails/arms and torso). Run an interior pure-magenta pass (`dist <= 55` and `r > g + 70` and `b > g + 70`) *before* 1px boundary despill.
- **Stray AI-Baked Props:** If Gemini bakes unwanted static `Zzz`s or sparkles onto a pose (e.g. `closed`), inspect connected-component pixel counts on the quadrant first, then zero foreground components smaller than `min_area = 1500` (verifying character + halo stay intact).
- **Canvas Sizing (`150×120`):** Slender anime sprites look tiny at `target_h = 74`. Use **`target_h = 100`**, **`max_w = 116`**, **`FOOT_Y = 115`**, **`_draw_typing_bar(..., y=8)`**, and **hop amplitude `<= 5 px`** so halos never clip at `y = 0`.
- **PR Invariants (if upstreaming):** `150×120`, `cols <= 10`, explicit `loop: [lo, hi]`, `dance` = `40` frames `[5, 34]` at `65ms`, `angry`/`sad` = `42` frames `[6, 35]`.

---

## 3. Local Skin Installation & NixOS Integration

1. Copy built `assets/<skin-id>/` directly into `~/.local/share/antigravity-atom/skins/<skin-id>/` — patched `atom_launch.py` (`pkgs/antigravity-atom/user-skins.patch`) discovers it automatically on next Antigravity launch without editing `~/lunar-witches` or running `nh os switch`.
2. Keep the existing NixOS integration in `~/lunar-witches` intact:
   - `modules/suites/ai/antigravity.nix`: `.gemini/config/plugins/atom` symlink, `antigravity-app.desktop` `Exec=` rewrite, and `--set ATOM_DEVTOOLS port` (required so Chromium writes `DevToolsActivePort` for `usage-monitor`'s top-right quota capsule alongside Atom).
   - `pkgs/antigravity-atom/default.nix`: `SIZE = { min: 96, max: 170, ofBar: 0.13 }` in `atom_inject.js`, `ATOM_DEVTOOLS=port` in `atom_launch.py`, and `./user-skins.patch`.
   - Verify patched Python in `/nix/store` with `python3 -c "import ast; ast.parse(...)"` (not `py_compile`).
3. Tell the user to fully quit & relaunch Antigravity to see the new skin.
