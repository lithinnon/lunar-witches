"""28-to-40 block remapping for Anima LLLite patches on Anima-2.9B.

Anima-2.9B expands the 28-block Anima-2B DiT to 40 blocks by inserting 12 new
blocks at indices {2, 5, 8, 11, 14, 17, 21, 24, 27, 30, 33, 36} (same layout as
ComfyUI-Anima-Ref-Adapter). ComfyUI's built-in `AnimaLLLiteApply` looks up
`lllite_dit_blocks_{block_index}_{target}` verbatim, which misaligns 28-block
LLLite checkpoints onto blocks 0..27 and skips blocks 28..39 on 2.9B.

This patch detects 28-block LLLite applied to a 40-block Anima-2.9B model and
remaps each original block index back to 0..27 while skipping inserted blocks.
2B models (28 blocks) and native 40-block LLLite checkpoints pass through
untouched.
"""

import logging

_LOG = logging.getLogger("ComfyUI-Anima-29B-LLLite-Remap")

# Exact 12 blocks inserted by Anima-2.9B's LLaMA-Pro interleaved block expansion.
_INSERTED_29B = frozenset((2, 5, 8, 11, 14, 17, 21, 24, 27, 30, 33, 36))

# Maps each original 2B block's new index in the 40-block 2.9B DiT -> its 0..27 index.
_MAP_40_TO_28 = {
    b40: b28
    for b28, b40 in enumerate(i for i in range(40) if i not in _INSERTED_29B)
}


def _get_model_block_count(model) -> int | None:
    dit = getattr(getattr(model, "model", None), "diffusion_model", None)
    blocks = getattr(dit, "blocks", None)
    return len(blocks) if blocks is not None else None


def _install_patch() -> None:
    try:
        import nodes
        import comfy.ldm.anima.lllite as lllite
    except Exception as exc:
        _LOG.warning("Skipping Anima-2.9B LLLite remap (import failed): %s", exc)
        return

    apply_cls = nodes.NODE_CLASS_MAPPINGS.get("AnimaLLLiteApply")
    if apply_cls is None:
        _LOG.warning("Skipping Anima-2.9B LLLite remap: AnimaLLLiteApply not in NODE_CLASS_MAPPINGS.")
        return

    if getattr(apply_cls.apply_patch, "_anima_29b_lllite_remapped", False):
        return

    orig_apply_patch = apply_cls.apply_patch
    orig_attn_call = lllite.AnimaLLLiteAttentionPatch.__call__
    orig_mlp_call = lllite.AnimaLLLiteMLPPatch.__call__

    def _patched_apply_patch(self, model, model_patch, image, strength, start_percent, end_percent, mask=None):
        (model_patched,) = orig_apply_patch(
            self, model, model_patch, image, strength, start_percent, end_percent, mask=mask
        )

        model_blocks = _get_model_block_count(model)
        lllite_blocks = getattr(getattr(model_patch, "model", None), "block_count", None)
        if model_blocks == 40 and lllite_blocks == 28:
            patches = model_patched.model_options.get("transformer_options", {}).get("patches", {})
            tagged = 0
            for p in patches.get("post_input", ()):
                if isinstance(p, lllite.AnimaLLLitePatch) and p.model_patch is model_patch:
                    p._anima_29b_block_map = _MAP_40_TO_28
                    tagged += 1
            _LOG.info(
                "Remapping 28-block Anima LLLite onto 40-block Anima-2.9B (%d patch(es), skipping 12 inserted blocks).",
                tagged,
            )
        return (model_patched,)

    def _patched_attn_call(self, q, k, v, pe=None, attn_mask=None, extra_options=None):
        block_map = getattr(self.patch, "_anima_29b_block_map", None)
        if block_map is None:
            return orig_attn_call(self, q, k, v, pe=pe, attn_mask=attn_mask, extra_options=extra_options)

        cond_emb = extra_options["model_patch_data"].get(self.patch)
        if cond_emb is None:
            return {"q": q, "k": k, "v": v, "pe": pe, "attn_mask": attn_mask}

        mapped_idx = block_map.get(extra_options["block_index"])
        if mapped_idx is None:
            return {"q": q, "k": k, "v": v, "pe": pe, "attn_mask": attn_mask}

        values = {"q": q, "k": k, "v": v}
        for value_name, target in self.targets.items():
            values[value_name] = self.patch.model_patch.model.apply(
                values[value_name], cond_emb, mapped_idx, target, self.patch.strength
            )
        return {"q": values["q"], "k": values["k"], "v": values["v"], "pe": pe, "attn_mask": attn_mask}

    def _patched_mlp_call(self, args):
        block_map = getattr(self.patch, "_anima_29b_block_map", None)
        if block_map is None:
            return orig_mlp_call(self, args)

        cond_emb = args["transformer_options"]["model_patch_data"].get(self.patch)
        if cond_emb is None:
            return args

        mapped_idx = block_map.get(args["transformer_options"]["block_index"])
        if mapped_idx is None:
            return args

        args["x"] = self.patch.model_patch.model.apply(
            args["x"], cond_emb, mapped_idx, "mlp_layer1", self.patch.strength
        )
        return args

    _patched_apply_patch._anima_29b_lllite_remapped = True
    apply_cls.apply_patch = _patched_apply_patch
    lllite.AnimaLLLiteAttentionPatch.__call__ = _patched_attn_call
    lllite.AnimaLLLiteMLPPatch.__call__ = _patched_mlp_call
    _LOG.info("Installed Anima-2.9B 28-to-40 block LLLite remap hook on %s.", apply_cls)


_install_patch()

NODE_CLASS_MAPPINGS = {}
NODE_DISPLAY_NAME_MAPPINGS = {}
