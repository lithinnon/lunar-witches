# lunar-witches

Dendritic NixOS configuration for `lunar-qualia` (AMD Ryzen AI Max+ 392, Radeon 8060S).

---

## 1. Architecture

Six-tier decoupled dendritic tree (see [ADR 0010](./retrospects/adr/0010-six-tier-dendritic-decomposition.md)):

```
lunar-witches/
├── hosts/          # Host leaf compositions and partition manifests
├── modules/
│   ├── core/       # Universal baseline (Nix, nh, sudo, locale, nix-ld)
│   ├── roles/      # Form factor roles (laptop, desktop, server, boot)
│   ├── hardware/   # Hardware and silicon traits
│   ├── features/   # Opt-in services (sops, syncthing, chulawifi, impermanence)
│   ├── suites/     # Software suites (niri, apps, gaming, ai, development)
│   └── users/      # Declarative Home Manager user profiles
├── pkgs/           # In-tree derivations (mem-ttm, asus-power-sync)
├── shells/         # Flake devShells (default)
├── spirit-world/   # (Private submodule) Encrypted SOPS secrets, overlays & credentials
└── retrospects/    # (Worktree branch) Indexed knowledge base (ADRs, manuals, proofs)
```

> **Public / Private Boundary:** `lunar-witches` evaluates and builds cleanly as a public baseline. Personal tokens, internal SSH aliases, campus Wi-Fi, and private overlays manifest automatically when `spirit-world` is checked out.

---

## 2. Development Shells

- `nix develop`: Core Flake hacking (`nixd`, `nixfmt`).

ROCm comes from [therock-nixos](https://github.com/lithinnon/therock-nixos), the system's only ROCm: the system has its diagnostics (`rocminfo`, `amd-smi`), and GPU projects link it in their own flake:

- Python (torch, flash-attn): `nix flake init -t github:lithinnon/therock-nixos`
- HIP/C++: `nix flake init -t github:lithinnon/therock-nixos#hip`
- Ad-hoc HIP shell: `nix develop github:lithinnon/therock-nixos#gfx1151`

---

## 3. Daily Operations

```bash
nix fmt                                                                             # Format syntax
nh os build /home/nnon/lunar-witches --dry                                          # Dry evaluation
nh os build /home/nnon/lunar-witches                                                # Build generation
nh os switch /home/nnon/lunar-witches                                               # Activate generation
nh clean all --keep 3                                                               # Prune old generations
```

---

## 4. Documentation

Technical documentation is indexed in [`./retrospects/README.md`](./retrospects/README.md):
- **ADRs:** [`./retrospects/adr/`](./retrospects/adr/)
- **Manuals:** [`./retrospects/manuals/amd-ai-compute-stack.md`](./retrospects/manuals/amd-ai-compute-stack.md) & [`./retrospects/manuals/adding-hosts.md`](./retrospects/manuals/adding-hosts.md)
- **Proofs:** [`./retrospects/proofs/`](./retrospects/proofs/)
- **Troubleshooting:** [`./retrospects/troubleshooting/nixos-desktop-quirks.md`](./retrospects/troubleshooting/nixos-desktop-quirks.md)
