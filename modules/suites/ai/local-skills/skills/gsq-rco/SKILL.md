---
name: gsq-rco
description: >-
  Quantize LLMs with GSQ candidate banks and disk-streamed KL-RCO mixed-precision
  allocation, pack and publish clean Hugging Face artifacts, or re-allocate
  existing @gsq-banks for new bitrates. Load references/loom-bridge.md when
  packaging or serving the result on AMD Loom.
---

# GSQ + Streamed KL-RCO Quantization

Run Hessian-aware GSQ (`b2`/`b3`/`b4`) followed by disk-streamed top-K KL-RCO
(`KL(P_bf16 || P_quant)`) under strict VRAM/size budgets, keeping reusable GSQ
candidate banks separated from the deployable package.

## 1. Calibration Preparation

1. **Always prepend `<bos>`** (e.g., token `2` on Gemma-4) at position `0` of every
   calibration chunk, and version cache filenames when chunk construction changes
   (e.g., `calib_bos_{N}x{seqlen}_s{seed}.pt`). Models with attention sinks
   collapse—especially in final layers—when calibrated on raw un-BOS'd slices.
2. Match calibration sequence length to the model's sliding window (e.g., `1024`)
   and blend domains matching the target workload (prose, dialogue/RP, general web).

## 2. GSQ Candidate Bank Generation (`b2`, `b3`, `b4`)

1. Run per-layer GSQ on a high-throughput GPU (e.g., Colab L4 with `micro_bs=4`,
   TF32 enabled, OOM auto-fallback, and periodic HF checkpoint sync).
2. Before running RCO, sanity-check layer `0..N-1` against BF16: if the final layer
   shows outlier `rel_err` or distorted `layer_scalar` (common on un-BOS'd runs),
   pin the final layer's linear matrices to lossless `q8_0` in RCO and packing.

## 3. Disk-Streamed Top-K KL-RCO

Apply these invariants in any `streamed_rco.py` run:

1. **Force causal SDPA explicitly**: When building the skeleton model under
   `with torch.device("meta"):`, set `text_cfg._attn_implementation = "sdpa"`
   before instantiation and pass explicit float causal and sliding-window masks
   (`-inf` masked) in both the BF16 reference pass and RCO forward/backward.
2. **GPU decompression**: Move `weight_packed` and `weight_scale` to GPU before
   calling cached `PackedQuantizationCompressor().decompress(...)` with a cached
   `QuantizationScheme` dict (`~10×` faster than CPU decompression).
3. **Protect sensitive layers**:
   - Pin `full_attention` `q/k/o_proj` matrices to `4`-bit (`--protect-full-attn`).
   - Pin the final layer's linear matrices to `8`-bit `Q8_0` (`--protect-last-layer-q8`)
     when any tail distortion exists or headroom allows.
4. **Upstream `RCO` & `transformers` signatures**:
   - `LayerGroup(group_id=i, layer_names=[k], pattern=k)`
   - `type(text_model.rotary_emb)(text_cfg).to(device)`
5. **Completion check**: Verify Step 0–1 KL drops smoothly well below `~1.5`,
   `actual_bpp` meets target, and all pinned matrices hold their assigned bitwidths
   in `rco_assignment.json`.

## 4. Hugging Face Branch Hygiene & Local Cleanup

Keep the default `main` branch lean for end users while preserving reusable GSQ
banks on a dedicated branch:

1. Create `gsq-banks` from `main` (or push `checkpoints/gsq_out/` directly to
   `revision="gsq-banks"`).
2. Remove `checkpoints/` from `main` and commit only the deployable weights,
   configs, `rco_assignment.json`, `pkg_sizing.json`, and model card (`README.md`).
3. **Resolving symlinks**: On `HfApi.create_commit`, resolve every local path with
   `os.path.realpath()` so symlinked weight/MTP files upload as real blobs.
4. **Verify before pruning local files**: Check remote `api.list_repo_files` and
   `api.get_paths_info(..., revision="main")` byte sizes against local
   `os.path.getsize(os.path.realpath(...))` for every large artifact before
   deleting local candidate banks or intermediate caches.

## 5. AMD Loom Target

When packaging, testing kernels, generating `model.json.lock`, or serving the
quantized output on AMD Loom (`hrx-loom`), read
[`references/loom-bridge.md`](./references/loom-bridge.md).
