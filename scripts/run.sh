#!/usr/bin/env bash
# Compila um arquivo .rs com símbolos de depuração e grava o trace JSON.
#
#   scripts/run.sh examples/01_ipaddr.rs
#
# Saída: build/<nome>.trace.json e build/<nome>.stdout
set -euo pipefail

if [[ $# -ne 1 ]]; then
    echo "uso: $0 caminho/do/arquivo.rs" >&2
    exit 2
fi

root="$(cd "$(dirname "$0")/.." && pwd)"
src="$(realpath "$1")"
name="$(basename "$src" .rs)"
# O nome do crate não pode começar com dígito: 01_ipaddr vira ex_01_ipaddr.
crate="$name"
[[ "$crate" =~ ^[0-9] ]] && crate="ex_$crate"
build="$root/build"
mkdir -p "$build"

rustc -g -C opt-level=0 --crate-name "$crate" "$src" -o "$build/$crate"

RT_CRATE="$crate" \
RT_SOURCE="$src" \
RT_OUT="$build/$name.trace.json" \
RT_STDOUT="$build/$name.stdout" \
RT_RUSTC="$(rustc --version)" \
gdb -batch -nx -x "$root/tracer/trace.py" "$build/$crate"

steps=$(python3 -c "import json,sys; t=json.load(open(sys.argv[1])); print(len(t['steps']), t['stop_reason'])" "$build/$name.trace.json")
echo "trace: build/$name.trace.json (passos, motivo da parada: $steps)"
