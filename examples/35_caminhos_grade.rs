// Caminhos em grade. Primeiro, quantos caminhos vão do canto de cima ao de
// baixo andando só para a direita e para baixo, sem passar pelos muros (#):
// cada célula soma a de cima e a da esquerda. Depois, a busca em largura (BFS)
// acha a menor distância até cada célula, andando nas quatro direções.
use std::collections::VecDeque;

fn contar_caminhos(grade: &[Vec<char>]) -> Vec<Vec<u32>> {
    let (linhas, colunas) = (grade.len(), grade[0].len());
    let mut caminhos = vec![vec![0; colunas]; linhas];
    for linha in 0..linhas {
        for coluna in 0..colunas {
            if grade[linha][coluna] == '#' {
                continue;
            }
            if linha == 0 && coluna == 0 {
                caminhos[linha][coluna] = 1;
                continue;
            }
            let cima = if linha > 0 { caminhos[linha - 1][coluna] } else { 0 };
            let esquerda = if coluna > 0 { caminhos[linha][coluna - 1] } else { 0 };
            caminhos[linha][coluna] = cima + esquerda;
        }
    }
    caminhos
}

fn distancias(grade: &[Vec<char>]) -> Vec<Vec<i32>> {
    let (linhas, colunas) = (grade.len(), grade[0].len());
    let mut dist = vec![vec![-1; colunas]; linhas];
    let mut fila: VecDeque<(usize, usize)> = VecDeque::new();
    dist[0][0] = 0;
    fila.push_back((0, 0));
    while let Some((linha, coluna)) = fila.pop_front() {
        // abaixo, à direita, acima e à esquerda (passar de 0 para trás vira um
        // número enorme, que o teste l < linhas descarta)
        let vizinhos = [
            (linha + 1, coluna),
            (linha, coluna + 1),
            (linha.wrapping_sub(1), coluna),
            (linha, coluna.wrapping_sub(1)),
        ];
        for (l, c) in vizinhos {
            if l < linhas && c < colunas && grade[l][c] != '#' && dist[l][c] == -1 {
                dist[l][c] = dist[linha][coluna] + 1;
                fila.push_back((l, c));
            }
        }
    }
    dist
}

fn main() {
    let grade: Vec<Vec<char>> = ["..#", "...", "#.."].iter().map(|s| s.chars().collect()).collect();
    let caminhos = contar_caminhos(&grade);
    let dist = distancias(&grade);
    println!("{} {}", caminhos[2][2], dist[2][2]);
}
