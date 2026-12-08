// Enums e match: a tag diz qual variante está ativa; Option<&T> usa o nicho do ponteiro
enum Mensagem {
    Sair,
    Mover { x: i32, y: i32 },
    Escrever(String),
    Cor(u8, u8, u8),
}

fn descrever(m: &Mensagem) -> String {
    match m {
        Mensagem::Sair => String::from("sair"),
        Mensagem::Mover { x, y } => format!("mover para {x},{y}"),
        Mensagem::Escrever(texto) => format!("escrever {texto}"),
        Mensagem::Cor(r, g, b) => format!("cor {r} {g} {b}"),
    }
}

fn mais_um(x: Option<i32>) -> Option<i32> {
    match x {
        None => None,
        Some(n) => Some(n + 1),
    }
}

fn main() {
    let mensagens = [
        Mensagem::Mover { x: 3, y: 4 },
        Mensagem::Escrever(String::from("oi")),
        Mensagem::Cor(255, 128, 0),
        Mensagem::Sair,
    ];
    for m in &mensagens {
        let texto = descrever(m);
        println!("{texto}");
    }
    let seis = mais_um(Some(5));
    let nada = mais_um(None);
    println!("{seis:?} {nada:?}");
}
