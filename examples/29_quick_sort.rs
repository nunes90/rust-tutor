// Quick sort: escolhe um pivô, põe os menores antes dele e os maiores depois
// (partição de Lomuto) e ordena cada lado. Tudo no mesmo vetor: cada chamada
// recebe uma fatia dele.
fn quick_sort(v: &mut [i32]) {
    if v.len() <= 1 {
        return;
    }
    let p = particao(v);
    quick_sort(&mut v[..p]);
    quick_sort(&mut v[p + 1..]);
}

fn particao(v: &mut [i32]) -> usize {
    let pivo = v[v.len() - 1];
    let mut i = 0;
    for j in 0..v.len() - 1 {
        if v[j] < pivo {
            v.swap(i, j);
            i += 1;
        }
    }
    let ultimo = v.len() - 1;
    v.swap(i, ultimo);
    i
}

fn main() {
    let mut numeros = vec![7, 2, 9, 4, 3, 8];
    quick_sort(&mut numeros);
    println!("{numeros:?}");
}
