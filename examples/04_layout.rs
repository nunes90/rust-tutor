// Caso de teste do layout genérico (fase 1): nenhum destes tipos é tratado
// de forma especial pelo traçador.
#![allow(dead_code)]

struct Ponto {
    a: u8,
    b: u32,
    c: u16,
}

enum Forma {
    Circulo(f64),
    Retangulo(f64, f64),
}

enum Comando {
    Sair,
    Mover { x: i32, y: i32 },
    Escrever(String),
    Cor(u8, u8, u8),
}

enum Direcao {
    Norte,
    Sul,
}

fn main() {
    let p = Ponto { a: 1, b: 2, c: 3 }; // compilador reordena; sobra padding
    let t = (1u8, 2u64); // 7 bytes de padding
    let f = Forma::Circulo(1.5); // tag separada
    let m = Comando::Mover { x: 3, y: -1 }; // nicho na String de `Escrever`
    let n = 7;
    let r: Option<&i32> = Some(&n); // nicho no ponteiro: None é o endereço 0
    let d = Direcao::Sul; // enum sem dados: o valor inteiro é a tag
    let a = [10u16, 20, 30];
    println!("{} {} {}", p.a, t.0, a[1]);
}
