//! Cache pequeno em memória: o mesmo código com a mesma entrada dá o mesmo resultado.
//!
//! A chave é um hash de (rota, versão do rustc, código, entrada). Quando enche,
//! sai o item mais antigo.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

use serde_json::Value;

pub struct Cache {
    capacity: usize,
    items: HashMap<u64, Value>,
    order: VecDeque<u64>,
}

impl Cache {
    pub fn new(capacity: usize) -> Self {
        Cache {
            capacity,
            items: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn key(route: &str, rustc: &str, code: &str, stdin: &str) -> u64 {
        // DefaultHasher::new() usa sempre a mesma semente, ao contrário do HashMap.
        let mut h = DefaultHasher::new();
        (route, rustc, code, stdin).hash(&mut h);
        h.finish()
    }

    pub fn get(&self, key: u64) -> Option<Value> {
        self.items.get(&key).cloned()
    }

    pub fn put(&mut self, key: u64, value: Value) {
        if self.capacity == 0 {
            return;
        }
        if self.items.insert(key, value).is_none() {
            self.order.push_back(key);
        }
        while self.order.len() > self.capacity {
            if let Some(old) = self.order.pop_front() {
                self.items.remove(&old);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn descarta_o_mais_antigo() {
        let mut c = Cache::new(2);
        c.put(1, json!(1));
        c.put(2, json!(2));
        c.put(3, json!(3));
        assert!(c.get(1).is_none());
        assert_eq!(c.get(3), Some(json!(3)));
    }
}
