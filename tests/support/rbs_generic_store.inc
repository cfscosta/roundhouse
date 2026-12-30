#[derive(Clone, Default)]
pub struct Store<K, V> {
    _marker: std::marker::PhantomData<fn() -> (V,)>,
    pub data: std::collections::HashMap<K, serde_json::Value>,
}

impl<K: Clone + Eq + std::hash::Hash, V: Clone> Store<K, V> {
    pub fn new(data: std::collections::HashMap<K, serde_json::Value>) -> Self {
        let mut data: std::collections::HashMap<K, serde_json::Value> = data;
        Self { data, _marker: std::marker::PhantomData }
    }

    pub fn missing(&self, key: K) -> bool {
        self.data.get(&key).cloned().unwrap_or(serde_json::Value::Null).is_null()
    }

    pub fn present(&self, key: K) -> bool {
        !self.data.get(&key).cloned().unwrap_or(serde_json::Value::Null).is_null()
    }

    pub fn absent(&self, key: K) -> bool {
        self.data.get(&key).cloned().is_none_or(|v| v.is_null())
    }

    pub fn equal(&self, key: K) -> bool {
        self.data.get(&key).cloned().is_none_or(|v| v.is_null())
    }

    pub fn different(&self, key: K) -> bool {
        !self.data.get(&key).cloned().is_none_or(|v| v.is_null())
    }
}
