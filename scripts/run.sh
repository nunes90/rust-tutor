#!/usr/bin/env bash
# Compila um arquivo .rs com símbolos de depuração e grava o trace JSON.
#
#   scripts/run.sh examples/01_ipaddr.rs [entrada.txt]
#
# Se existir examples/<nome>.stdin, ele é usado como entrada padrão.
# Saída: build/<nome>.trace.json, build/<nome>.stdout e build/<nome>.stderr.
# Código de saída: 0 com trace gravado (inclusive panic), 1 se não compilou.
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 ]]; then
    echo "uso: $0 caminho/do/arquivo.rs [entrada.txt]" >&2
    exit 2
fi

root="$(cd "$(dirname "$0")/.." && pwd)"
src="$(realpath "$1")"
name="$(basename "$src" .rs)"
stdin="${2:-}"
if [[ -z "$stdin" && -f "${src%.rs}.stdin" ]]; then
    stdin="${src%.rs}.stdin"
fi
[[ -n "$stdin" ]] && stdin="$(realpath "$stdin")"

# O nome do crate não pode começar com dígito: 01_ipaddr vira ex_01_ipaddr.
crate="$name"
[[ "$crate" =~ ^[0-9] ]] && crate="ex_$crate"
build="$root/build"
mkdir -p "$build"
out="$build/$name.trace.json"
rustc_version="$(cd "$root" && rustc --version)"

compile() {
    (cd "$root" && rustc -g -C opt-level=0 --edition 2024 --crate-name "$crate" --error-format=json \
        "$1" -o "$build/$crate" 2> "$build/$name.diagnostics.json")
}

# O traçador roda sobre uma cópia preparada (tracer/instrument.py: o último `let`
# de cada bloco fica visível), com o mesmo nome de arquivo e as mesmas linhas. Se
# a cópia não compilar, vale o original, que também dá as mensagens de erro.
mkdir -p "$build/instr"
traced="$build/instr/$(basename "$src")"
python3 "$root/tracer/instrument.py" "$src" "$traced"
if ! compile "$traced"; then
    traced="$src"
    if ! compile "$src"; then
        python3 "$root/tracer/compile_errors.py" "$build/$name.diagnostics.json" "$src" "$out" "$rustc_version"
        echo "não compilou: erros em $out" >&2
        exit 1
    fi
fi

RT_CRATE="$crate" \
RT_SOURCE="$traced" \
RT_OUT="$out" \
RT_STDOUT="$build/$name.stdout" \
RT_STDERR="$build/$name.stderr" \
RT_STDIN="$stdin" \
RT_RUSTC="$rustc_version" \
timeout "${RT_HARD_TIMEOUT:-60}" gdb -batch -nx -x "$root/tracer/trace.py" "$build/$crate" > "$build/$name.gdb.log" 2>&1

python3 - "$out" <<'EOF'
import json, sys
t = json.load(open(sys.argv[1]))
print(f"trace: {sys.argv[1]} ({len(t['steps'])} passos, parada: {t['stop_reason']})")
EOF
