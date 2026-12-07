// Caso de teste: código que não compila. O trace traz os erros do rustc e nenhum passo.

fn main() {
    let s = String::from("oi");
    let t = s;
    println!("{s} {t}"); // erro: `s` foi movido para `t`
}
