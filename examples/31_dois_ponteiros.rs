// Dois ponteiros e janela deslizante. Na aba Array, esq e dir se aproximam
// pelas pontas do vetor ordenado; depois, a janela [inicio, fim] anda uma
// posição por vez, somando quem entra e tirando quem sai.
fn par_com_soma(v: &[i32], alvo: i32) -> Option<(usize, usize)> {
    let (mut esq, mut dir) = (0, v.len() - 1);
    while esq < dir {
        let soma = v[esq] + v[dir];
        if soma == alvo {
            return Some((esq, dir));
        } else if soma < alvo {
            esq += 1;
        } else {
            dir -= 1;
        }
    }
    None
}

fn maior_janela(v: &[i32], k: usize) -> i32 {
    let mut soma: i32 = v[..k].iter().sum();
    let mut melhor = soma;
    for fim in k..v.len() {
        let inicio = fim + 1 - k;
        soma += v[fim] - v[inicio - 1];
        melhor = melhor.max(soma);
    }
    melhor
}

fn main() {
    let numeros = vec![1, 3, 4, 6, 8, 11, 15];
    let par = par_com_soma(&numeros, 14);
    let janela = maior_janela(&numeros, 3);
    println!("{par:?} {janela}");
}
