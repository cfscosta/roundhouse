#[derive(Clone, Default)]
pub struct Packed<K, V> {
    pub key: K,
    pub items: Vec<V>,
    pub other: V,
}

impl<K: Clone + Eq + std::hash::Hash + ToString, V: Clone + serde::Serialize> Packed<K, V> {
    pub fn new(key: K, items: Vec<V>, other: V) -> Self {
        let mut key: K = key;
        let mut items: Vec<V> = items;
        let mut other: V = other;
        Self { key, items, other }
    }

    pub fn pack(&self, key: K, value: V) -> Vec<serde_json::Value> {
        vec![serde_json::Value::Object(serde_json::Map::from_iter([((key).to_string(), serde_json::to_value(&(value)).expect("generic value"))])), serde_json::Value::from(1_i64)]
    }
}
pub struct Builder;

impl Builder {
    pub fn build() -> Packed<i64, serde_json::Value> {
        Packed::<i64, serde_json::Value>::new(7_i64, vec![serde_json::Value::from(1_i64), serde_json::Value::Null], serde_json::Value::from("x"))
    }
}
