pub struct Conta {
    pub titular: String,
    pub saldo: u64,
}

impl Conta {
    pub fn nova(titular: &str) -> Conta {
        let titular = String::from(titular);
        Conta { titular, saldo: 0 }
    }

    pub fn depositar(&mut self, valor: u64) {
        self.saldo += valor;
    }

    pub fn encerrar(self) -> String {
        self.titular
    }
}

pub fn total(contas: &[Conta]) -> u64 {
    let mut soma = 0;
    for c in contas {
        soma += c.saldo;
    }
    soma
}
