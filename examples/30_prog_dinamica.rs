// Programação dinâmica: o tamanho da maior subsequência comum (LCS) de duas
// palavras. dp[i][j] é a resposta para os i primeiros caracteres de `a` e os j
// primeiros de `b`; a aba Tabela mostra a tabela sendo preenchida.
fn lcs(a: &[u8], b: &[u8]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut dp = vec![vec![0; m + 1]; n + 1];
    for i in 1..n + 1 {
        for j in 1..m + 1 {
            if a[i - 1] == b[j - 1] {
                dp[i][j] = dp[i - 1][j - 1] + 1;
            } else {
                dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]);
            }
        }
    }
    dp[n][m]
}

fn main() {
    let tamanho = lcs(b"CASA", b"ASSA");
    println!("{tamanho}");
}
