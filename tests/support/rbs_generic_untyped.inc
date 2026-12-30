#[derive(Clone, Default)]
pub struct Lookup<T> {
    _marker: std::marker::PhantomData<fn() -> (T,)>,
}

impl<T: Clone> Lookup<T> {
    pub fn new() -> Self {
        Self { _marker: std::marker::PhantomData }
    }

    pub fn echo(&self, k: T) -> T {
        k
    }
}

impl Lookup<()> {
    pub fn run() -> serde_json::Value {
        Lookup::<serde_json::Value>::new().echo(serde_json::Value::from(42_i64))
    }
    pub fn bare() -> serde_json::Value {
        Lookup::<serde_json::Value>::new().echo(serde_json::Value::from(43_i64))
    }
}

#[derive(Clone, Default)]
pub struct Tagged<T> {
    _marker: std::marker::PhantomData<fn() -> (T,)>,
    pub label: String,
    pub code: i64,
}

impl<T: Clone> Tagged<T> {
    pub fn new(label: &str, code: i64) -> Self {
        let mut label: String = (label).to_string();
        let mut code: i64 = code;
        Self { label, code, _marker: std::marker::PhantomData }
    }

    pub fn echo(&self, k: T) -> T {
        k
    }
}

impl Tagged<()> {
    pub fn run() -> serde_json::Value {
        Tagged::<serde_json::Value>::new("ok", 1_i64).echo(serde_json::Value::from(42_i64))
    }
    pub fn bare() -> serde_json::Value {
        Tagged::<serde_json::Value>::new("ok", 1_i64).echo(serde_json::Value::from(43_i64))
    }
}
