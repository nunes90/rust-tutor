//! Erros de compilação: converte a saída `--error-format=json` do `rustc`.
//!
//! Mesmo formato de `tracer/compile_errors.py` (ver docs/formato-do-trace.md).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CompileError {
    pub level: String,
    pub code: Option<String>,
    pub message: String,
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
        .filter(|d| d.level == "error" || d.level == "warning")
        .filter(|d| !d.message.starts_with("aborting due to"))
        .map(|d| {
            let span = d.spans.iter().find(|s| s.is_primary);
            CompileError {
                level: d.level,
                code: d.code.map(|c| c.code),
                message: d.message,
                line: span.map(|s| s.line_start),
                column: span.map(|s| s.column_start),
                end_line: span.map(|s| s.line_end),
                end_column: span.map(|s| s.column_end),
                label: span.and_then(|s| s.label.clone()),
                rendered: d.rendered,
            }
        })
        .collect()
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
    }
}
