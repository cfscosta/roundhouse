#[derive(Clone, Default)]
pub struct Reading<T> {
    pub x: T,
}

impl<T: Clone + serde::Serialize> Reading<T> {
    pub fn new(x: T) -> Self {
        let mut x: T = x;
        Self { x }
    }

    pub fn typed(&self) -> T {
        self.x.clone()
    }

    pub fn raw(&self) -> serde_json::Value {
        serde_json::to_value(&(self.x)).expect("generic value")
    }

    pub fn explicit(&self) -> serde_json::Value {
        return serde_json::to_value(&(self.x)).expect("generic value")
    }

    pub fn via(&self) -> serde_json::Value {
        serde_json::to_value(&(self.typed())).expect("generic value")
    }

    pub fn argument(&self, x: T) -> serde_json::Value {
        serde_json::to_value(&(x)).expect("generic value")
    }

    pub fn choose(&self, flag: bool, x: T) -> serde_json::Value {
        if flag { serde_json::to_value(&(self.x)).expect("generic value") } else { serde_json::to_value(&(x)).expect("generic value") }
    }
}
#[derive(Clone, Default)]
pub struct MixedReading<T> {
    pub item: T,
    pub x: serde_json::Value,
}

impl<T: Clone> MixedReading<T> {
    pub fn new(item: T, x: serde_json::Value) -> Self {
        let mut item: T = item;
        let mut x: serde_json::Value = x;
        Self { item, x }
    }

    pub fn raw(&self) -> serde_json::Value {
        self.x.clone()
    }
}
