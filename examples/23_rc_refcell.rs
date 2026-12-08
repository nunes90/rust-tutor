// Rc e RefCell: vários donos para o mesmo valor (strong conta quantos) e mudança com borrow_mut
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let saldo = Rc::new(RefCell::new(100));
    let conta_a = Rc::clone(&saldo);
    let conta_b = Rc::clone(&saldo);
    *conta_a.borrow_mut() -= 30;
    {
        let mut valor = conta_b.borrow_mut();
        *valor += 5;
    }
    drop(conta_a);
    println!("{} {}", saldo.borrow(), Rc::strong_count(&saldo));
}
