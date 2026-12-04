#!/usr/bin/env bash
# Compara la fusión de texto de git con smerge sobre el corpus de escenarios reales.
set -euo pipefail
bin="${1:-target/release/smerge}"
git_conf=0; smerge_clean=0; smerge_conf=0; ok=0; total=0
printf '%-40s %-14s %-14s %s\n' escenario "git merge-file" smerge "¿esperado?"
for d in tests/corpus/*/; do
  total=$((total + 1))
  e=$(ls "$d" | sed -n 's/^base\.//p')
  name=$(basename "$d")
  if git merge-file -p "$d/ours.$e" "$d/base.$e" "$d/theirs.$e" >/dev/null 2>&1; then g=limpio; else g=conflicto; git_conf=$((git_conf + 1)); fi
  out=$(mktemp)
  if "$bin" files "$d/base.$e" "$d/ours.$e" "$d/theirs.$e" -o "$out" 2>/dev/null; then
    s=limpio; smerge_clean=$((smerge_clean + 1))
    if [ -f "$d/expected.$e" ] && cmp -s "$out" "$d/expected.$e"; then v=sí; ok=$((ok + 1)); else v=NO; fi
  else
    s=conflicto; smerge_conf=$((smerge_conf + 1))
    if [ -f "$d/CONFLICT" ]; then v=sí; ok=$((ok + 1)); else v=NO; fi
  fi
  rm -f "$out"
  printf '%-40s %-14s %-14s %s\n' "$name" "$g" "$s" "$v"
done
echo
echo "git merge-file: $git_conf/$total con conflicto"
echo "smerge:         $smerge_clean resueltos limpios, $smerge_conf conflictos semánticos conservados"
echo "coinciden con lo esperado: $ok/$total"
test "$ok" -eq "$total"
