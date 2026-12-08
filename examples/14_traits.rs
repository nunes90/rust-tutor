// Traits: o que o #[derive] gera fica de fora; Display e Drop escritos à mão aparecem no passo a passo
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
struct Ponto {
    x: i32,
    y: i32,
}

struct Nome(String);

impl fmt::Display for Nome {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "<{}>", self.0)
    }
}

impl Drop for Nome {
    fn drop(&mut self) {
        println!("tchau {}", self.0);
    }
}

fn main() {
    let p = Ponto { x: 1, y: 2 };
    let q = p.clone();
    println!("{:?} {}", q, p == q);
    let n = Nome(String::from("Ana"));
    println!("{n}");
}
