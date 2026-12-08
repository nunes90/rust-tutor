// Referências para dentro de um Vec e de um Box: a seta vai até o elemento ou o campo
struct Ponto {
    x: i32,
    y: i32,
}

impl Ponto {
    fn mover(&mut self, dx: i32) {
        self.x += dx;
    }
}

fn main() {
    let mut pontos = vec![Ponto { x: 1, y: 2 }, Ponto { x: 3, y: 4 }, Ponto { x: 5, y: 6 }];
    pontos[0].mover(10);
    let segundo = &pontos[1];
    let y = &segundo.y;
    let caixa = Box::new(Ponto { x: 7, y: 8 });
    let campo = &caixa.y;
    let mut soma = 0;
    for p in &pontos {
        soma += p.x;
    }
    println!("{} {} {soma}", y, campo);
}
