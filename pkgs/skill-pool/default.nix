# Builds a flat, read-only skill pool from a skill repository.
#
# Supports both flat (`skills/<name>/SKILL.md`, buckets = [ "" ]) and
# bucketed (`skills/<bucket>/<name>/SKILL.md`) source layouts.
#
# Output layout (one level deep — what every harness's scanner expects):
#   $out/skills/<name>/SKILL.md
#
# `cp -rL` dereferences any repo-internal symlinks so the store copy is
# self-contained, and all skills in a pool remain adjacent in $out/skills so
# sibling relative paths resolve cleanly.
{
  pkgs,
  name,
  src,
  buckets ? [ "" ],
}:

let
  globs = builtins.concatStringsSep " " (
    map (
      bucket: if bucket == "" then ''"${src}/skills/"*'' else ''"${src}/skills/${bucket}/"*''
    ) buckets
  );
in
pkgs.runCommand name { } ''
  mkdir -p $out/skills
  for dir in ${globs}; do
    [ -f "$dir/SKILL.md" ] || continue
    skill="$(basename "$dir")"
    mkdir -p "$out/skills/$skill"
    cp -rL "$dir/." "$out/skills/$skill/"
    find "$out/skills/$skill" \( -name '__pycache__' -o -name '*.pyc' \) -exec rm -rf {} +
  done
  echo "packaged $(find $out/skills -mindepth 1 -maxdepth 1 -type d | wc -l) skills into $out/skills"
''
