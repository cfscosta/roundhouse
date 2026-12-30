#[derive(Clone, Default)]
pub struct Mixed<T, U, V, W> {
    _marker: std::marker::PhantomData<fn() -> (W,)>,
    pub item: T,
    pub other: U,
    pub keep: V,
}

impl<T: Clone + serde::Serialize, U: Clone + serde::Serialize, V: Clone, W: Clone + serde::Serialize> Mixed<T, U, V, W> {
    pub fn new(item: T, other: U, keep: V) -> Self {
        let mut item: T = item;
        let mut other: U = other;
        let mut keep: V = keep;
        Self { item, other, keep, _marker: std::marker::PhantomData }
    }

    pub fn with_int(&self) -> Vec<serde_json::Value> {
        vec![serde_json::to_value(&(self.item)).expect("generic value"), serde_json::Value::from(1_i64)]
    }

    pub fn pack(&self, flag: bool, x: T) -> serde_json::Value {
        serde_json::Value::Array(vec![match flag {
                true => { serde_json::to_value(&(x)).expect("generic value") },
                _ => { serde_json::Value::from(1_i64) }
            }])
    }

    pub fn mapping(&self) -> std::collections::HashMap<String, serde_json::Value> {
        std::collections::HashMap::from([(("item").to_string(), serde_json::to_value((self.other).clone()).expect("tuple component")), (("count").to_string(), serde_json::Value::from(1_i64))])
    }

    pub fn mixed_len(&self, x: W) -> i64 {
        vec![serde_json::to_value(&(x)).expect("generic value"), serde_json::Value::from(1_i64)].len() as i64
    }

    pub fn plain(&self) -> Vec<V> {
        vec![(self.keep).clone()]
    }
}
