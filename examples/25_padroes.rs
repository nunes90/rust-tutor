// Padrões: desestruturar tuplas e structs, guardas no match, @ e let-else
struct Ponto {
    x: i32,
    y: i32,
}

fn classificar(p: &Ponto) -> &'static str {
    match p {
        Ponto { x: 0, y: 0 } => "origem",
        Ponto { x, y: 0 } if *x > 0 => "eixo x positivo",
        Ponto { x: _, y: 0 } => "eixo x negativo",
        Ponto { y: 1..=9, .. } => "perto do eixo",
        _ => "longe",
    }
}

fn faixa(n: u32) -> String {
    match n {
        pequeno @ 0..=9 => format!("um dígito: {pequeno}"),
        grande => format!("vários dígitos: {grande}"),
    }
}

fn main() {
    let pontos = [Ponto { x: 0, y: 0 }, Ponto { x: -2, y: 0 }, Ponto { x: 5, y: 3 }];
    for p in &pontos {
        let nome = classificar(p);
        println!("{nome}");
    }
    let (a, (b, c)) = (1, (2.5, "três"));
    let Some(dobro) = Some(a * 2) else {
        return;
    };
    println!("{a} {b} {c} {dobro} {}", faixa(42));
}
