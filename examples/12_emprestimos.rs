// Empréstimos: & e &mut, até onde cada um vale (NLL) e quem segura a referência
fn maior(a: &Vec<i32>) -> i32 {
    let mut m = a[0];
    for &x in a {
        if x > m {
            m = x;
        }
    }
    m
}

fn dobrar(v: &mut Vec<i32>) {
    for x in v.iter_mut() {
        *x *= 2;
    }
}

fn main() {
    let mut numeros = vec![3, 1, 4];
    let r1 = &numeros;
    let r2 = &numeros;
    println!("{} {}", r1.len(), r2[0]);
    let m = maior(&numeros);
    dobrar(&mut numeros);
    let ultimo = numeros.last_mut().unwrap();
    *ultimo += m;
    numeros.push(9);
    println!("{numeros:?}");
}
