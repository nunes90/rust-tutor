// Trait objects: Box<dyn Forma> guarda o ponteiro para os dados e outro para a vtable do tipo concreto
trait Forma {
    fn area(&self) -> f64;
}

struct Quadrado {
    lado: f64,
}

struct Circulo {
    raio: f64,
}

impl Forma for Quadrado {
    fn area(&self) -> f64 {
        self.lado * self.lado
    }
}

impl Forma for Circulo {
    fn area(&self) -> f64 {
        3.14 * self.raio * self.raio
    }
}

fn main() {
    let formas: Vec<Box<dyn Forma>> = vec![Box::new(Quadrado { lado: 2.0 }), Box::new(Circulo { raio: 1.0 })];
    let mut total = 0.0;
    for f in &formas {
        total += f.area();
    }
    println!("{total}");
}
