# AMD Loom Packaging & Serving Bridge (`hrx-loom 0.3.0`)

Use this reference when turning GSQ-RCO outputs into a verified, `loom-fetch`-ready
Loom package and serving it on AMD GPUs (e.g., Strix Halo `gfx1151`, 22.37 GB TTM).

## 1. Packing Mixed-Precision Weights (`gsq2/3/4` + `q8_0`)

1. Pack trunk linears from `rco_assignment.json` into Loom `.safetensors` using
   `gsq2`/`gsq3`/`gsq4` (`group_size=128`) and standard GGML `q8_0` (`34 B / 32 vals`)
   for `bw == 8` matrices and tied `token_embd.weight`; store norms and
   `layer_output_scale` as `f32`.
2. Enforce combined size budget (`main.safetensors + mtp_gguf`) strictly under
   target in both decimal `GB` (`1000^3`) and binary `GiB` (`1024^3`).

## 2. Building the Loom Package (`kit_gemma4_gsq`)

1. Set `"bos_id": None` in `cfg.json` when the Gemma-4 chat template already
   handles `<bos>` (matches official `loom-fun` Gemma-4 cards).
2. Pass `--draft assist --drafter <mtp.gguf>` (and `--sizing-json`) to `build.py`.
3. **Kernel test suite**: `run_kernel_tests.sh` expects `VENV=/path/to/venv`
   containing `bin/python` and `bin/loom-test`, plus positional `PACKAGE` and
   `TESTDIR` arguments. Symlink those two binaries into a scratch venv dir, run
   `make_kernel_tests.py` + `run_kernel_tests.sh`, and require **100% pass**
   (including `q8_0` and `gsq2/3/4` cases) before serving.

## 3. Serving on 22.37 GB TTM (`gfx1151`)

1. **Use default elastic backing**: Pass `--device=amdgpu --memory_bytes=21000000000`
   and **omit** `--pool_backing=fixed` (fixed backing eagerly commits weights + KV +
   conservative workspace and triggers `IREE HAL RESOURCE_EXHAUSTED` on 22.37 GB TTM).
2. **Never run two 15 GB servers concurrently**: When comparing `--draft assist` vs
   `--draft none` for greedy equivalence (`temperature=0.0`) and `tok/s`, stop the
   first `loom-serve` daemon cleanly before starting the second.
3. **KV cache note**: Current `kit_gemma4_gsq` sizes KV uniformly (`~983 KB/pos`
   on Gemma-4 31B) without SWA ring-buffering, so keep `--memory-gib 20.5`
   (`4096` context) for 22.37 GB TTM builds unless SWA ring-buffering is enabled.

## 4. Portable Lockfile & HF `loom-fetch` Verification

1. Generate `model.json.lock` inside the package directory before uploading:
   ```bash
   loom-fetch --update-lock --all-variants --lock-scope assets /path/to/pkg/model.json
   ```
   Verify `model.json.lock` contains only relative paths (`parameter/...`,
   `tokenizer.json`) and remove any stray 0-byte `.loom-fetch.lock` before commit.
2. Verify remote acquisition non-interactively after upload:
   ```bash
   HF_TOKEN="$(python3 -c 'from huggingface_hub import get_token; print(get_token() or "")')" \
     loom-fetch --no-input --dry-run --output /tmp/loom_fetch_test huggingface:<owner>/<repo>
   rm -rf /tmp/loom_fetch_test
   ```
