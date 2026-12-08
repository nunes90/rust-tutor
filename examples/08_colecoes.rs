#![allow(dead_code)]
use std::collections::VecDeque;
use std::rc::Rc;
struct No { valor: i32, prox: Option<Box<No>> }
fn main() {
    let v = vec![String::from("a"), String::from("bc")];
    let b = Box::new(42u64);
    let r = Rc::new(7i32);
    let r2 = Rc::clone(&r);
    let n = 5;
    let rn = &n;
    let lit = "oi";
    let fatia = &v[..];
    let lista = No { valor: 1, prox: Some(Box::new(No { valor: 2, prox: None })) };
    let mut dq = VecDeque::new(); dq.push_back(1u8); dq.push_front(0u8);
    println!("{}", v.len());
}
