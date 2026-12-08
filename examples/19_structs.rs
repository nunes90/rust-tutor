// Structs e métodos: campos lado a lado na memória, &self aponta para a struct de quem chamou
struct Retangulo {
    largura: u32,
    altura: u32,
}

impl Retangulo {
    fn quadrado(lado: u32) -> Retangulo {
        Retangulo { largura: lado, altura: lado }
    }

    fn area(&self) -> u32 {
        self.largura * self.altura
    }

    fn cabe(&self, outro: &Retangulo) -> bool {
        self.largura > outro.largura && self.altura > outro.altura
    }
}

fn main() {
    let grande = Retangulo { largura: 30, altura: 50 };
    let pequeno = Retangulo::quadrado(10);
    let largo = Retangulo { largura: 60, ..grande };
    let area = grande.area();
    let cabe = grande.cabe(&pequeno);
    println!("{area} {cabe} {}", largo.area());
}
