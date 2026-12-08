// Fatias: um &str e um &[i32] são um ponteiro para dentro de outro valor, mais o tamanho
fn primeira_palavra(texto: &str) -> &str {
    for (i, letra) in texto.bytes().enumerate() {
        if letra == b' ' {
            return &texto[..i];
        }
    }
    texto
}

fn main() {
    let frase = String::from("olá mundo");
    let palavra = primeira_palavra(&frase);
    let numeros = [10, 20, 30, 40, 50];
    let meio = &numeros[1..4];
    println!("{palavra} {meio:?}");
}
