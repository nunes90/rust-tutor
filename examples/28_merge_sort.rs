// Merge sort: divide ao meio, ordena cada metade (recursão) e junta as duas.
// Na aba Chamadas, a árvore mostra cada metade e o vetor ordenado que voltou.
fn merge_sort(v: &[i32]) -> Vec<i32> {
    if v.len() <= 1 {
        return v.to_vec();
    }
    let meio = v.len() / 2;
    let esq = merge_sort(&v[..meio]);
    let dir = merge_sort(&v[meio..]);
    juntar(&esq, &dir)
}

fn juntar(a: &[i32], b: &[i32]) -> Vec<i32> {
    let mut saida = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] <= b[j] {
            saida.push(a[i]);
            i += 1;
        } else {
            saida.push(b[j]);
            j += 1;
        }
    }
    saida.extend_from_slice(&a[i..]);
    saida.extend_from_slice(&b[j..]);
    saida
}

fn main() {
    let numeros = vec![38, 27, 43, 3, 9];
    let ordenado = merge_sort(&numeros);
    println!("{ordenado:?}");
}
