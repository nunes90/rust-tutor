//! Testes das rotas, chamando o router direto (sem abrir porta).

use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rust_tutor::app::{AppState, router};
use rust_tutor::config::Config;
use rust_tutor::pipeline::Pipeline;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn app() -> Router {
    let mut config = Config::for_root(Config::default_root());
    config.limits.run_timeout = Duration::from_secs(2);
    config.limits.trace_timeout = Duration::from_secs(10);
    config.limits.max_steps = 40;
    config.limits.max_output_bytes = 4096;
    config.limits.memory_bytes = 512 * 1024 * 1024;
    // Builds de projetos num cache só dos testes (persiste entre execuções).
    config.cache_dir = std::env::temp_dir().join("rust-tutor-tests-cache");
    router(AppState::new(
        Pipeline::new(config).await.expect("rustc e gdb instalados"),
    ))
}

async fn send(
    app: &Router,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Option<String>, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(
            body.map(|b| Body::from(b.to_string()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let cache = response
        .headers()
        .get("x-cache")
        .map(|v| v.to_str().unwrap().to_string());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, cache, value)
}

fn example(name: &str) -> String {
    std::fs::read_to_string(
        Config::default_root()
            .join("examples")
            .join(format!("{name}.rs")),
    )
    .unwrap()
}

#[tokio::test]
async fn health_mostra_as_versoes() {
    let (status, _, v) = send(&app().await, "GET", "/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(v["rustc"].as_str().unwrap().starts_with("rustc "));
    assert!(v["gdb"].as_str().unwrap().contains("gdb"));
    assert_eq!(v["edition"], "2024");
}

#[tokio::test]
async fn lista_os_exemplos_com_titulo_e_entrada() {
    let (status, _, v) = send(&app().await, "GET", "/api/examples", None).await;
    assert_eq!(status, StatusCode::OK);
    let list = v.as_array().unwrap();
    assert!(list.len() >= 9);
    let ip = list.iter().find(|e| e["name"] == "01_ipaddr").unwrap();
    assert!(ip["title"].as_str().unwrap().contains("nicho"));
    let entrada = list.iter().find(|e| e["name"] == "06_entrada").unwrap();
    assert_eq!(entrada["stdin"], "3\n");
    // galeria: na ordem dos capítulos, com nome curto e seção
    assert_eq!(entrada["chapter"], 2);
    assert_eq!(list[0]["name"], "06_entrada");
    let ownership = list.iter().find(|e| e["name"] == "10_ownership").unwrap();
    assert_eq!(ownership["section"], "Ownership");
    assert_eq!(ownership["label"], "Move e drop");
}

#[tokio::test]
async fn traca_o_ipaddr_com_nicho_e_heap() {
    let (status, cache, t) = send(
        &app().await,
        "POST",
        "/api/trace",
        Some(json!({ "code": example("01_ipaddr") })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("miss"));
    assert_eq!(t["stop_reason"], "exited");
    assert_eq!(t["stdout"], "tamanho de IpAddr: 24\n");
    let steps = t["steps"].as_array().unwrap();
    let all_locals: Vec<&Value> = steps
        .iter()
        .flat_map(|s| s["frames"][0]["locals"].as_array().unwrap())
        .collect();
    let home = all_locals.iter().find(|v| v["name"] == "_home").unwrap();
    assert_eq!(home["layout"]["enums"][0]["kind"], "niche");
    let texts: Vec<&str> = steps
        .iter()
        .flat_map(|s| s["heap"].as_array().unwrap())
        .filter_map(|o| o["text"].as_str())
        .collect();
    assert!(texts.contains(&"::1"));
}

#[tokio::test]
async fn erro_de_compilacao_vira_trace_sem_passos() {
    let (status, _, t) = send(
        &app().await,
        "POST",
        "/api/trace",
        Some(json!({ "code": example("07_erro_compilacao") })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(t["stop_reason"], "compile_error");
    assert_eq!(t["compile_errors"][0]["code"], "E0382");
    assert_eq!(t["compile_errors"][0]["line"], 6);
    assert_eq!(t["steps"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn panic_para_no_passo_do_panico() {
    let (_, _, t) = send(
        &app().await,
        "POST",
        "/api/trace",
        Some(json!({ "code": example("05_panic") })),
    )
    .await;
    assert_eq!(t["stop_reason"], "panic");
    assert!(
        t["panic"]["message"]
            .as_str()
            .unwrap()
            .contains("index out of bounds")
    );
    assert_eq!(
        t["steps"].as_array().unwrap().last().unwrap()["panic"],
        true
    );
}

#[tokio::test]
async fn laco_infinito_para_no_limite_de_passos() {
    let code = "fn main() {\n    let mut x = 0u64;\n    loop {\n        x = x.wrapping_add(1);\n    }\n}\n";
    let (_, _, t) = send(
        &app().await,
        "POST",
        "/api/trace",
        Some(json!({ "code": code })),
    )
    .await;
    assert_eq!(t["stop_reason"], "max_steps");
    assert_eq!(t["steps"].as_array().unwrap().len(), 40);
}

#[tokio::test]
async fn run_usa_a_entrada_e_responde_do_cache_na_segunda_vez() {
    let app = app().await;
    let body = json!({ "code": example("06_entrada"), "stdin": "3\n" });
    let (status, cache, v) = send(&app, "POST", "/api/run", Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("miss"));
    assert_eq!(v["compiled"], true);
    assert_eq!(v["run"]["exit_code"], 0);
    assert!(
        v["run"]["stdout"]
            .as_str()
            .unwrap()
            .ends_with("i = 3, soma = 6\n")
    );
    let (_, cache, v2) = send(&app, "POST", "/api/run", Some(body)).await;
    assert_eq!(cache.as_deref(), Some("hit"));
    assert_eq!(v, v2);
}

#[tokio::test]
async fn run_com_erro_de_compilacao() {
    let (_, _, v) = send(
        &app().await,
        "POST",
        "/api/run",
        Some(json!({ "code": "fn main() { let x: i32 = \"a\"; }" })),
    )
    .await;
    assert_eq!(v["compiled"], false);
    assert_eq!(v["compile_errors"][0]["code"], "E0308");
    assert!(v["run"].is_null());
}

#[tokio::test]
async fn run_para_um_laco_infinito_pelo_tempo() {
    let (_, cache, v) = send(
        &app().await,
        "POST",
        "/api/run",
        Some(json!({ "code": "fn main() { loop {} }" })),
    )
    .await;
    assert_eq!(v["run"]["timed_out"], true);
    assert_eq!(cache.as_deref(), Some("miss"));
}

#[tokio::test]
async fn run_corta_saida_grande() {
    let code = "fn main() { for i in 0..100000 { println!(\"linha {i}\"); } }";
    let (_, _, v) = send(
        &app().await,
        "POST",
        "/api/run",
        Some(json!({ "code": code })),
    )
    .await;
    assert_eq!(v["run"]["truncated"], true);
    assert_eq!(v["run"]["stdout"].as_str().unwrap().len(), 4096);
    assert_eq!(v["run"]["exit_code"], 0);
}

#[tokio::test]
async fn run_com_panic_sai_com_101() {
    let (_, _, v) = send(
        &app().await,
        "POST",
        "/api/run",
        Some(json!({ "code": example("05_panic") })),
    )
    .await;
    assert_eq!(v["run"]["exit_code"], 101);
    assert!(v["run"]["stderr"].as_str().unwrap().contains("panicked"));
}

#[tokio::test]
async fn limite_de_memoria_derruba_o_programa() {
    let code = "fn main() { let v = vec![1u8; 2 << 30]; println!(\"{}\", v[0]); }";
    let (_, _, v) = send(
        &app().await,
        "POST",
        "/api/run",
        Some(json!({ "code": code })),
    )
    .await;
    assert_ne!(v["run"]["exit_code"], 0, "{v}");
    assert!(
        v["run"]["stderr"]
            .as_str()
            .unwrap()
            .contains("memory allocation"),
        "{v}"
    );
}

#[tokio::test]
async fn codigo_grande_demais_e_recusado() {
    let code = "a".repeat(65 * 1024);
    let (status, _, v) = send(
        &app().await,
        "POST",
        "/api/run",
        Some(json!({ "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(v["error"].as_str().unwrap().contains("64 KB"));
}

#[tokio::test]
async fn limite_de_memoria_vale_so_para_o_programa_no_trace() {
    // O GDB não recebe limite de memória (o GDB 18 não inicia com 1 GB);
    // o programa recebe, e morre com SIGABRT ao passar dele.
    let code = "fn main() {\n    let n = 2usize << 30;\n    let v = vec![1u8; n];\n    println!(\"{}\", v[0]);\n}\n";
    let (status, _, t) = send(
        &app().await,
        "POST",
        "/api/trace",
        Some(json!({ "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    assert_eq!(t["stop_reason"], "signal", "{t}");
    assert_eq!(t["signal"], "SIGABRT");
    assert!(t["stderr"].as_str().unwrap().contains("memory allocation"));
    let last = t["steps"].as_array().unwrap().last().unwrap();
    assert_eq!(last["signal"], "SIGABRT");
    assert_eq!(last["line"], 3);
}

#[tokio::test]
async fn trace_mostra_move_e_destino() {
    let (_, _, t) = send(
        &app().await,
        "POST",
        "/api/trace",
        Some(json!({ "code": example("10_ownership") })),
    )
    .await;
    assert_eq!(t["ownership"]["available"], true, "{}", t["ownership"]);
    let steps = t["steps"].as_array().unwrap();
    let states: Vec<(String, String, String)> = steps
        .iter()
        .flat_map(|s| {
            s["frames"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|f| f["locals"].as_array().unwrap().iter())
        })
        .filter_map(|v| {
            let o = v.get("ownership")?;
            Some((
                v["name"].as_str()?.to_string(),
                o["state"].as_str()?.to_string(),
                o.get("to")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ))
        })
        .collect();
    assert!(
        states.contains(&("s".into(), "moved".into(), "t".into())),
        "{states:?}"
    );
    assert!(states.contains(&("t".into(), "moved".into(), "consome()".into())));
    assert!(states.contains(&("v".into(), "moved".into(), "drop()".into())));
    assert!(states.contains(&("par".into(), "partially_moved".into(), "".into())));
    assert!(
        !states.iter().any(|(n, s, _)| n == "x" && s != "live"),
        "x é Copy"
    );
}

// ------------------------------------------------------------------ projetos

fn banco() -> String {
    Config::default_root()
        .join("examples/projetos/banco")
        .to_string_lossy()
        .into_owned()
}

#[tokio::test]
async fn abre_um_projeto_com_binarios_e_arquivos() {
    let (status, _, p) = send(
        &app().await,
        "POST",
        "/api/project/open",
        Some(json!({ "path": format!("{}/src", banco()) })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{p}");
    assert!(
        p["root"]
            .as_str()
            .unwrap()
            .ends_with("examples/projetos/banco")
    );
    assert_eq!(p["name"], "banco");
    assert_eq!(p["default_bin"], "banco");
    let paths: Vec<&str> = p["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["src/main.rs", "src/conta.rs", "Cargo.toml"]);
    assert!(
        p["files"][1]["content"]
            .as_str()
            .unwrap()
            .contains("pub struct Conta")
    );
}

#[tokio::test]
async fn pasta_que_nao_e_projeto_da_400() {
    let dir = tempfile::tempdir().unwrap();
    let (status, _, v) = send(
        &app().await,
        "POST",
        "/api/project/open",
        Some(json!({ "path": dir.path() })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(v["error"].is_string());
    let (status, _, _) = send(
        &app().await,
        "POST",
        "/api/project/open",
        Some(json!({ "path": "relativo/x" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn traca_um_projeto_em_varios_arquivos() {
    let (status, _, t) = send(
        &app().await,
        "POST",
        "/api/project/trace",
        Some(json!({ "path": banco(), "bin": "banco" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    assert_eq!(t["stop_reason"], "exited");
    assert_eq!(t["stdout"], "Ana saiu; total era 50\n");
    assert_eq!(t["project"]["bin"], "banco");
    assert_eq!(t["ownership"]["available"], true);
    let steps = t["steps"].as_array().unwrap();
    let files: Vec<&str> = steps.iter().map(|s| s["file"].as_str().unwrap()).collect();
    assert_eq!(files[0], "src/main.rs");
    assert!(files.contains(&"src/conta.rs"));
    // Dentro de `encerrar`, a variável `primeira` de main já foi movida.
    let inside = steps
        .iter()
        .find(|s| {
            s["frames"][0]["function"]
                .as_str()
                .unwrap()
                .ends_with("encerrar")
        })
        .unwrap();
    assert_eq!(inside["frames"][0]["file"], "src/conta.rs");
    let primeira = inside["frames"][1]["locals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "primeira")
        .unwrap();
    assert_eq!(primeira["ownership"]["state"], "moved");
}

#[tokio::test]
async fn projeto_com_erro_diz_o_arquivo() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"quebrado\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/main.rs"),
        "mod outro;\nfn main() { outro::f(); }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/outro.rs"),
        "pub fn f() {\n    let x: u32 = \"texto\";\n}\n",
    )
    .unwrap();
    let (status, _, t) = send(
        &app().await,
        "POST",
        "/api/project/trace",
        Some(json!({ "path": root, "bin": "quebrado" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    assert_eq!(t["stop_reason"], "compile_error");
    let error = t["compile_errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["level"] == "error")
        .unwrap();
    assert_eq!(error["code"], "E0308");
    assert_eq!(error["file"], "src/outro.rs");
    assert_eq!(error["line"], 2);

    // Binário que não existe: o erro do cargo vem como erro de compilação.
    let (_, _, r) = send(
        &app().await,
        "POST",
        "/api/project/run",
        Some(json!({ "path": root, "bin": "nao-existe" })),
    )
    .await;
    assert_eq!(r["compiled"], false);
    assert!(
        r["compile_errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("nao-existe")
    );
}

#[tokio::test]
async fn executa_um_projeto() {
    let (status, _, r) = send(
        &app().await,
        "POST",
        "/api/project/run",
        Some(json!({ "path": banco(), "bin": "banco" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["compiled"], true);
    assert_eq!(r["run"]["stdout"], "Ana saiu; total era 50\n");
    assert_eq!(r["run"]["exit_code"], 0);
}

#[tokio::test]
async fn trace_mostra_emprestimos_ate_o_ultimo_uso() {
    let (_, _, t) = send(
        &app().await,
        "POST",
        "/api/trace",
        Some(json!({ "code": example("12_emprestimos") })),
    )
    .await;
    assert_eq!(t["ownership"]["borrows"], true, "{}", t["ownership"]);
    let steps = t["steps"].as_array().unwrap();
    let numeros_at = |line: u64| {
        let step = steps.iter().find(|s| s["line"] == line).unwrap();
        step["frames"][0]["locals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "numeros")
            .unwrap()
            .clone()
    };
    let at_22 = numeros_at(22);
    let holders: Vec<&str> = at_22["borrowed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["holder"].as_str().unwrap())
        .collect();
    assert_eq!(holders, ["r1", "r2"]);
    // NLL: depois do último uso de r1 e r2, numeros está livre de novo
    assert!(numeros_at(23).get("borrowed").is_none());
    assert_eq!(numeros_at(26)["borrowed"][0]["mut"], true);
}

#[tokio::test]
async fn regex_com_o_crate_de_verdade() {
    let (status, _, r) = send(
        &app().await,
        "POST",
        "/api/regex",
        Some(json!({
            "pattern": r"(?P<n>\d+)",
            "text": "ação 12 e 345",
            "flags": { "case_insensitive": false },
            "replacement": "<$n>",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "ok");
    assert_eq!(r["matches"].as_array().unwrap().len(), 2);
    assert_eq!(r["matches"][0]["start"], 5); // UTF-16: "ação " tem 5 unidades
    assert_eq!(r["replaced"], "ação <12> e <345>");
    let (_, _, e) = send(
        &app().await,
        "POST",
        "/api/regex",
        Some(json!({ "pattern": "a(?<=b)", "text": "" })),
    )
    .await;
    assert_eq!(e["status"], "error");
    assert!(e["message"].as_str().unwrap().contains("look-around"));
}

#[tokio::test]
async fn complexidade_por_funcao() {
    let code = "fn bolha(v: &mut [i32]) {\n    for i in 0..v.len() {\n        for j in 0..v.len() - 1 - i {\n            if v[j] > v[j + 1] { v.swap(j, j + 1); }\n        }\n    }\n}\n\nfn main() {\n    let mut v = vec![3, 1, 2];\n    bolha(&mut v);\n}\n";
    let (status, _, r) = send(
        &app().await,
        "POST",
        "/api/complexity",
        Some(json!({ "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["ok"], true);
    let bolha = &r["functions"][0];
    assert_eq!(bolha["name"], "bolha");
    assert_eq!(bolha["time"], "O(n²)");
    assert_eq!(bolha["time_class"], "n2");
    assert_eq!(bolha["space"], "O(1)");
    let dominante = bolha["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["dominant"] == true)
        .unwrap();
    assert_eq!(dominante["line"], 3);
    let (_, _, e) = send(
        &app().await,
        "POST",
        "/api/complexity",
        Some(json!({ "code": "fn main( {" })),
    )
    .await;
    assert_eq!(e["ok"], false);
    assert_eq!(e["error"]["line"], 1);
}

#[tokio::test]
async fn o_ultimo_let_do_bloco_aparece() {
    // Sem a preparação do código, `b` nunca apareceria: o escopo dele não tem
    // nenhuma instrução e o LLVM descarta a variável.
    let code = "fn main() {\n    let a = 1;\n    let b = 2;\n}\n";
    let (status, _, t) = send(
        &app().await,
        "POST",
        "/api/trace",
        Some(json!({ "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    let last = t["steps"].as_array().unwrap().last().unwrap().clone();
    let names: Vec<&str> = last["frames"][0]["locals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["b", "a"]);
    // numa const fn também funciona; se a cópia preparada não compilasse, valeria o original
    let code = "const fn um() -> i32 {\n    let x = 1;\n    x\n}\nconst fn nada() {\n    let y = 2;\n}\nfn main() {\n    nada();\n    let z = um();\n    println!(\"{z}\");\n}\n";
    let (_, _, t) = send(
        &app().await,
        "POST",
        "/api/trace",
        Some(json!({ "code": code })),
    )
    .await;
    assert_eq!(t["stop_reason"], "exited", "{t}");
    assert!(t["compile_errors"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn projeto_mostra_o_ultimo_let_e_nao_muda_os_arquivos() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"ultimo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    let main = "mod conta;\nfn main() {\n    let a = conta::dobro(2);\n    let b = a + 1;\n}\n";
    let conta = "pub fn dobro(x: i32) -> i32 {\n    let d = x * 2;\n    d\n}\n";
    std::fs::write(root.join("src/main.rs"), main).unwrap();
    std::fs::write(root.join("src/conta.rs"), conta).unwrap();
    let (status, _, t) = send(
        &app().await,
        "POST",
        "/api/project/trace",
        Some(json!({ "path": root, "bin": "ultimo" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    assert_eq!(t["stop_reason"], "exited", "{t}");
    let steps = t["steps"].as_array().unwrap();
    let last = steps.last().unwrap();
    assert_eq!(last["file"], "src/main.rs");
    let names: Vec<&str> = last["frames"][0]["locals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["b", "a"]);
    // os passos dentro do outro módulo também têm o caminho relativo dele
    assert!(steps.iter().any(|s| s["file"] == "src/conta.rs"));
    // os arquivos do usuário ficam como estavam
    assert_eq!(
        std::fs::read_to_string(root.join("src/main.rs")).unwrap(),
        main
    );
    assert_eq!(
        std::fs::read_to_string(root.join("src/conta.rs")).unwrap(),
        conta
    );
}

#[tokio::test]
async fn lista_as_pastas_para_escolher_o_projeto() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    std::fs::create_dir_all(base.join("Projeto/src")).unwrap();
    std::fs::write(base.join("Projeto/Cargo.toml"), "[package]\nname = \"p\"\n").unwrap();
    std::fs::create_dir_all(base.join("anotacoes")).unwrap();
    std::fs::create_dir_all(base.join(".escondida")).unwrap();
    std::fs::create_dir_all(base.join("target")).unwrap();
    std::fs::write(base.join("arquivo.txt"), "x").unwrap();
    let app = app().await;
    let (status, _, r) = send(
        &app,
        "POST",
        "/api/fs/dirs",
        Some(json!({ "path": base.display().to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    let entries: Vec<(String, bool)> = r["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["name"].as_str().unwrap().to_string(),
                e["cargo"].as_bool().unwrap(),
            )
        })
        .collect();
    // só pastas, sem as escondidas nem target, em ordem sem distinguir maiúsculas
    assert_eq!(
        entries,
        [("anotacoes".to_string(), false), ("Projeto".to_string(), true)]
    );
    assert_eq!(r["cargo"], false);
    let canon = std::fs::canonicalize(base).unwrap();
    assert_eq!(r["path"], canon.display().to_string());
    assert_eq!(
        r["parent"],
        canon.parent().unwrap().display().to_string()
    );
    // dentro do projeto: a própria pasta é um projeto
    let (_, _, p) = send(
        &app,
        "POST",
        "/api/fs/dirs",
        Some(json!({ "path": base.join("Projeto").display().to_string() })),
    )
    .await;
    assert_eq!(p["cargo"], true);
    let (status, _, e) = send(
        &app,
        "POST",
        "/api/fs/dirs",
        Some(json!({ "path": base.join("nao-existe").display().to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(e["error"].as_str().unwrap().contains("pasta não encontrada"), "{e}");
}

#[tokio::test]
async fn tipos_no_trace_e_com_repr_c() {
    let code = "struct Ponto { a: u8, b: u32, c: u16 }\nenum Forma { Circulo { r: f64 }, Nada }\nfn main() {\n    let p = Ponto { a: 1, b: 2, c: 3 };\n    let f = Forma::Circulo { r: 1.0 };\n    let n = Forma::Nada;\n    println!(\"{} {}\", p.a + p.c as u8 + p.b as u8, matches!(f, Forma::Nada) || matches!(n, Forma::Nada));\n}\n";
    let app = app().await;
    let (status, _, t) = send(&app, "POST", "/api/trace", Some(json!({ "code": code }))).await;
    assert_eq!(status, StatusCode::OK, "{t}");
    let types = t["types"].as_array().expect("types no trace");
    let ponto = types.iter().find(|x| x["name"] == "Ponto").expect("Ponto");
    assert_eq!(ponto["size"], 8);
    assert_eq!(ponto["align"], 4);
    // na ordem declarada, com o offset de cada um: o Rust pôs o b primeiro
    let offsets: Vec<(String, u64)> = ponto["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["name"].as_str().unwrap().to_string(), f["offset"].as_u64().unwrap()))
        .collect();
    assert_eq!(offsets, [("a".into(), 6), ("b".into(), 0), ("c".into(), 4)]);
    let forma = types.iter().find(|x| x["name"] == "Forma").expect("Forma");
    assert_eq!(forma["kind"], "enum");
    assert_eq!(forma["discriminant"]["kind"], "tag");
    let values: Vec<&str> = forma["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["value"].as_str().unwrap())
        .collect();
    assert_eq!(values, ["0", "1"]);

    let (status, _, r) = send(&app, "POST", "/api/layout/repr-c", Some(json!({ "code": code }))).await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["ok"], true, "{r}");
    let ponto = r["types"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "Ponto")
        .expect("Ponto com repr(C)");
    // na ordem declarada: a, 3 de padding, b, c, 2 de padding no fim
    assert_eq!(ponto["size"], 12);
    assert_eq!(ponto["fields"][1]["offset"], 4);

    let (_, _, e) = send(
        &app,
        "POST",
        "/api/layout/repr-c",
        Some(json!({ "code": "fn main() { let x: u8 = \"a\"; }" })),
    )
    .await;
    assert_eq!(e["ok"], false);
    assert!(e["reason"].as_str().unwrap().contains("não compila"), "{e}");
}
