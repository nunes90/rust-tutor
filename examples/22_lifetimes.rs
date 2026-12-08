// Lifetimes: a referência devolvida aponta para um dos argumentos, então não pode viver mais que eles
struct Trecho<'a> {
    parte: &'a str,
}

fn maior<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.len() >= b.len() { a } else { b }
}

fn main() {
    let texto = String::from("Era uma vez. Muito tempo atrás.");
    let primeira = texto.split('.').next().unwrap();
    let trecho = Trecho { parte: primeira };
    let resultado;
    {
        let outra = String::from("curta");
        resultado = maior(trecho.parte, outra.as_str()).len();
    }
    println!("{} {resultado}", trecho.parte);
}
