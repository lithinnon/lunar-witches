# Memory Index (lunar-witches)

> Read this file first. Open only the 1–2 files relevant to the current task.

## Verification & Cleanup
- [Open Verification & Cleanup](open-verification.md) — Standing multi-week host verification (`s2idle`, VRR debug), temporary `nixpkgs` 27.05 upstream workarounds, and Niri cross-toolkit UI/theme consistency todo. `s2idle, sleep, suspend, EBUSY, mmc0, vrr, edp, nixpkgs, workarounds, fastmcp, theming, ui, qt6ct`

## Security & Hardening
- [Hardening & Sandboxing Invariants](hardening-sandboxing.md) — Verified Tier-1 hardening gotchas: `/persist`+`/.snapshots` bypass under `ProtectHome=tmpfs`, `TRITON_HOME` leak in `comfyui`, `CLONE_NEWUSER` vs `sudo`/`conduct`, `stream-input`/`trusted-users`, `nftables`+`resolved`, and sandboxed AppImages. `security, hardening, systemd, sandbox, impermanence, persist, snapshots, bwrap, appimage, triton, comfyui, syncthing, input, trusted-users, nftables, resolved, sysctl`

## Runtime & Flake Quirks
- [Runtime, Power & Flake Quirks](runtime-quirks.md) — GNOME 50 portal `reduced-motion` `dconf` invariant, Antigravity App `NODE_OPTIONS` guard decision/fuse dependency, and Codeberg archive tarball flake URLs. `reduced-motion, dconf, portal, gnome, battery-reduced-motion, antigravity, electron, fuses, node-options, codeberg, bootvine, flake`

## Archive & ADRs (`retrospects` worktree — grep on demand, not indexed by `mem`)
- [Retrospects Index](../retrospects/README.md) — Entry map for ADRs (`0001`–`0019`), postmortems, proofs, and monthly session ledgers. `adr, history, ledger, postmortem, proof`
- [Desktop Quirks](../retrospects/troubleshooting/nixos-desktop-quirks.md) & [AMD AI Stack](../retrospects/manuals/amd-ai-compute-stack.md) — Living troubleshooting and Strix Halo ROCm/NPU reference manuals. `troubleshooting, quirks, rocm, npu, desktop`
