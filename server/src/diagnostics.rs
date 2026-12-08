//! Erros de compilação: converte a saída `--error-format=json` do `rustc`
//! e a saída `--message-format=json` do `cargo build`.
//!
//! Mesmo formato de `tracer/compile_errors.py` (ver docs/formato-do-trace.md).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CompileError {
    pub level: String,
    pub code: Option<String>,
    pub message: String,
    /// Arquivo do trecho principal: o nome (`main.rs`) num programa de um arquivo,
    /// o caminho relativo à raiz (`src/conta.rs`) num projeto Cargo.
    pub file: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub end_line: Option<u32>,
    pub end_column: Option<u32>,
    pub label: Option<String>,
    pub rendered: Option<String>,
}

/// Uma linha JSON do `rustc`. Só os campos usados aqui.
#[derive(Deserialize)]
struct RawDiagnostic {
    level: String,
    message: String,
    code: Option<RawCode>,
    #[serde(default)]
    spans: Vec<RawSpan>,
    rendered: Option<String>,
}

#[derive(Deserialize)]
struct RawCode {
    code: String,
}

#[derive(Deserialize)]
struct RawSpan {
    file_name: String,
    is_primary: bool,
    line_start: u32,
    line_end: u32,
    column_start: u32,
    column_end: u32,
    label: Option<String>,
}

/// Lê todas as linhas JSON e devolve erros e avisos, na ordem do `rustc`.
///
/// Linhas que não são JSON (o `rustc` às vezes escreve texto solto) e a
/// mensagem final "aborting due to N previous errors" são ignoradas.
pub fn parse(stderr: &str) -> Vec<CompileError> {
    stderr
        .lines()
        .filter(|line| line.trim_start().starts_with('{'))
        .filter_map(|line| serde_json::from_str::<RawDiagnostic>(line).ok())
        .filter_map(convert)
        .collect()
}

/// Uma linha JSON do `cargo build --message-format=json`.
#[derive(Deserialize)]
struct CargoMessage {
    reason: String,
    message: Option<RawDiagnostic>,
    target: Option<CargoTarget>,
    executable: Option<String>,
}

#[derive(Deserialize)]
struct CargoTarget {
    name: String,
    kind: Vec<String>,
}

/// Resultado de um `cargo build`: diagnósticos dos pacotes do projeto e o executável.
#[derive(Debug, Default)]
pub struct CargoBuild {
    pub diagnostics: Vec<CompileError>,
    pub executable: Option<String>,
}

/// Lê a saída JSON do `cargo build`. Os avisos de dependências do crates.io não
/// aparecem: o cargo já os silencia (`--cap-lints`).
pub fn parse_cargo(stdout: &str, bin: &str) -> CargoBuild {
    let mut build = CargoBuild::default();
    for line in stdout.lines().filter(|l| l.trim_start().starts_with('{')) {
        let Ok(msg) = serde_json::from_str::<CargoMessage>(line) else {
            continue;
        };
        match msg.reason.as_str() {
            "compiler-message" => {
                if let Some(e) = msg.message.and_then(convert) {
                    build.diagnostics.push(e);
                }
            }
            "compiler-artifact" => {
                let is_bin = msg
                    .target
                    .as_ref()
                    .is_some_and(|t| t.name == bin && t.kind.iter().any(|k| k == "bin"));
                if is_bin && msg.executable.is_some() {
                    build.executable = msg.executable;
                }
            }
            _ => {}
        }
    }
    build
}

fn convert(d: RawDiagnostic) -> Option<CompileError> {
    if !(d.level == "error" || d.level == "warning") || d.message.starts_with("aborting due to") {
        return None;
    }
    let span = d.spans.iter().find(|s| s.is_primary);
    Some(CompileError {
        level: d.level,
        code: d.code.map(|c| c.code),
        message: d.message,
        file: span.map(|s| s.file_name.clone()),
        line: span.map(|s| s.line_start),
        column: span.map(|s| s.column_start),
        end_line: span.map(|s| s.line_end),
        end_column: span.map(|s| s.column_end),
        label: span.and_then(|s| s.label.clone()),
        rendered: d.rendered,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converte_um_erro_e_ignora_o_resumo() {
        let stderr = concat!(
            r#"{"$message_type":"diagnostic","message":"borrow of moved value: `s`","code":{"code":"E0382","explanation":null},"level":"error","spans":[{"file_name":"main.rs","byte_start":1,"byte_end":2,"line_start":6,"line_end":6,"column_start":16,"column_end":19,"is_primary":true,"text":[],"label":"value borrowed here after move","suggested_replacement":null,"suggestion_applicability":null,"expansion":null}],"children":[],"rendered":"error[E0382]"}"#,
            "\n",
            r#"{"$message_type":"diagnostic","message":"aborting due to 1 previous error","code":null,"level":"error","spans":[],"children":[],"rendered":"error: aborting"}"#,
            "\n",
            "texto solto que não é JSON\n",
        );
        let errors = parse(stderr);
        assert_eq!(errors.len(), 1);
        let e = &errors[0];
        assert_eq!(e.code.as_deref(), Some("E0382"));
        assert_eq!((e.line, e.column), (Some(6), Some(16)));
        assert_eq!(e.label.as_deref(), Some("value borrowed here after move"));
        assert_eq!(e.file.as_deref(), Some("main.rs"));
    }

    #[test]
    fn le_a_saida_do_cargo() {
        let stdout = concat!(
            r#"{"reason":"compiler-message","package_id":"demo","target":{"name":"demo","kind":["bin"]},"message":{"$message_type":"diagnostic","message":"unused variable: `x`","code":{"code":"unused_variables","explanation":null},"level":"warning","spans":[{"file_name":"src/conta.rs","byte_start":1,"byte_end":2,"line_start":3,"line_end":3,"column_start":9,"column_end":10,"is_primary":true,"text":[],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}],"children":[],"rendered":"warning"}}"#,
            "\n",
            r#"{"reason":"compiler-artifact","package_id":"demo","target":{"name":"demo","kind":["bin"]},"executable":"/c/target/debug/demo","fresh":false}"#,
            "\n",
            r#"{"reason":"build-finished","success":true}"#,
            "\n",
        );
        let build = parse_cargo(stdout, "demo");
        assert_eq!(build.executable.as_deref(), Some("/c/target/debug/demo"));
        assert_eq!(build.diagnostics.len(), 1);
        assert_eq!(build.diagnostics[0].file.as_deref(), Some("src/conta.rs"));
        assert!(parse_cargo(stdout, "outro").executable.is_none());
    }
}
