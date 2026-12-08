// Closures: captura por &, por &mut e por move; closure passada para uma função e para um iterador
fn aplicar<F: Fn(i32) -> i32>(f: F, x: i32) -> i32 {
    f(x)
}

fn main() {
    let base = 10;
    let soma = |x: i32| {
        let r = x + base;
        r
    };
    let a = aplicar(soma, 5);
    let mut contador = 0;
    let mut incrementar = || {
        contador += 1;
    };
    incrementar();
    incrementar();
    println!("{contador}");
    let nome = String::from("Ana");
    let saudar = move || {
        let s = format!("oi, {nome}");
        s
    };
    let texto = saudar();
    let dobrados: Vec<i32> = vec![1, 2, 3].iter().map(|n| n * 2).collect();
    println!("{a} {texto} {dobrados:?}");
}
