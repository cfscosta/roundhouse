#[derive(Clone, Default)]
pub struct LocalTuple<T> {
    pub item: (T, T),
}

impl<T: Clone> LocalTuple<T> {
    pub fn new(item: (T, T)) -> Self {
        let mut item: (T, T) = item;
        Self { item }
    }

    pub fn tag(&self, i: i64, tag: serde_json::Value) -> serde_json::Value {
        let x = match (&(self.item), i) { (pair, 0 | -2) => Some(pair.0.clone()), (pair, 1 | -1) => Some(pair.1.clone()), _ => None::<T> };
        tag
    }
}
#[derive(Clone, Default)]
pub struct TupleRead<T> {
    pub item: (T, String),
}

impl<T: Clone + serde::Serialize> TupleRead<T> {
    pub fn optional(&self, i: i64) -> Option<serde_json::Value> {
        return match (&(self.item), i) { (pair, 0 | -2) => Some(serde_json::to_value(pair.0.clone()).expect("tuple component")), (pair, 1 | -1) => Some(serde_json::Value::from(pair.1.clone())), _ => None::<serde_json::Value> }
    }

    pub fn new(item: (T, String)) -> Self {
        let mut item: (T, String) = item;
        Self { item }
    }

    pub fn at(&self, i: i64) -> serde_json::Value {
        match (&(self.item), i) { (pair, 0 | -2) => serde_json::to_value(pair.0.clone()).expect("tuple component"), (pair, 1 | -1) => serde_json::Value::from(pair.1.clone()), _ => serde_json::Value::Null }
    }

    pub fn missing(&self) -> serde_json::Value {
        { let _ = &(self.item); serde_json::Value::Null }
    }
}
#[derive(Clone, Default)]
pub struct TupleStore<T, U> {
    pub item: Vec<(T, Option<U>)>,
}

impl<T: Clone, U: Clone> TupleStore<T, U> {
    pub fn new(item: Vec<(T, Option<U>)>) -> Self {
        let mut item: Vec<(T, Option<U>)> = item;
        Self { item }
    }
}
#[derive(Clone, Default, serde::Serialize)]
pub struct NestedValue<T> {
    pub value: T,
}

impl<T: Clone> NestedValue<T> {
    pub fn new(value: T) -> Self {
        let mut value: T = value;
        Self { value }
    }
}
#[derive(Clone, Default)]
pub struct NullableContainers<T> {
    pub pair: (Vec<T>, std::collections::HashMap<String, T>),
}

impl<T: Clone> NullableContainers<T> {
    pub fn new(pair: (Vec<T>, std::collections::HashMap<String, T>)) -> Self {
        let mut pair: (Vec<T>, std::collections::HashMap<String, T>) = pair;
        Self { pair }
    }
}
#[derive(Clone, Default)]
pub struct WidenValues<U> {
    _marker: std::marker::PhantomData<fn() -> (U,)>,
}

impl<U: Clone> WidenValues<U> {
    pub fn nullable(&self, xs: Vec<U>, ys: std::collections::HashMap<String, U>) -> NullableContainers<Option<U>> {
        NullableContainers::new(({ let __rh_tuple = (xs).clone(); __rh_tuple.into_iter().map(|v| Some(v)).collect::<Vec<_>>() }, { let __rh_tuple = (ys).clone(); __rh_tuple.into_iter().map(|(k, v)| (k, Some(v))).collect::<std::collections::HashMap<_, _>>() }))
    }
}
#[derive(Clone, Default)]
pub struct ResultOnly<U, V> {
    _marker: std::marker::PhantomData<fn() -> (U, V,)>,
}

impl<U: Clone + serde::Serialize, V: Clone + serde::Serialize> ResultOnly<U, V> {
    pub fn empty(&self) -> TupleRead<Option<U>> {
        TupleRead::new((None, ("x").to_string()))
    }

    pub fn present(&self, x: V) -> TupleRead<Option<V>> {
        TupleRead::new((Some(x), ("x").to_string()))
    }
}
#[derive(Clone, Default)]
pub struct ConditionalValue<A, B, C, D> {
    _marker: std::marker::PhantomData<fn() -> (A, B, C, D,)>,
}

impl<A: Clone + serde::Serialize, B: Clone + serde::Serialize, C: Clone + serde::Serialize, D: Clone + serde::Serialize> ConditionalValue<A, B, C, D> {
    pub fn branch(&self, flag: bool, x: A) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::Value::Array(vec![if flag { serde_json::to_value(&(x)).expect("generic value") } else { serde_json::Value::from(42_i64) }]), ("a").to_string()))
    }

    pub fn mapping(&self, flag: bool, x: B) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::Value::Object(serde_json::Map::from_iter([(("a").to_string(), if flag { serde_json::to_value(&(x)).expect("generic value") } else { serde_json::Value::from(42_i64) })])), ("a").to_string()))
    }

    pub fn logical(&self, flag: bool, x: C) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::Value::Array(vec![if flag { serde_json::to_value(&(x)).expect("generic value") } else { serde_json::Value::Bool(false) }]), ("a").to_string()))
    }

    pub fn sequence(&self, flag: bool, x: D) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::Value::Array(vec![if flag { let v = x; serde_json::to_value(&(v)).expect("generic value") } else { serde_json::Value::from(42_i64) }]), ("a").to_string()))
    }

    pub fn objects(&self, xs: std::collections::HashMap<String, NestedValue<i64>>) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::to_value((xs).clone()).expect("tuple component"), ("a").to_string()))
    }
}
#[derive(Clone, Default)]
pub struct TupleReturn<U> {
    _marker: std::marker::PhantomData<fn() -> (U,)>,
}

impl<U: Clone + serde::Serialize> TupleReturn<U> {
    pub fn boxed(&self, x: NestedValue<U>) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::to_value((x).clone()).expect("tuple component"), ("x").to_string()))
    }

    pub fn inline_list(&self, x: U) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::Value::Array(vec![serde_json::to_value(&(x)).expect("generic value")]), ("x").to_string()))
    }

    pub fn inline_map(&self, x: U) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::Value::Object(serde_json::Map::from_iter([(("a").to_string(), serde_json::to_value(&(x)).expect("generic value"))])), ("x").to_string()))
    }

    pub fn nested(&self, x: U) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::Value::Array(vec![serde_json::Value::Object(serde_json::Map::from_iter([(("a").to_string(), serde_json::to_value(&(x)).expect("generic value"))])), serde_json::Value::from(42_i64)]), ("x").to_string()))
    }

    pub fn inner(&self, x: Option<U>) -> TupleStore<serde_json::Value, serde_json::Value> {
        TupleStore::<serde_json::Value, serde_json::Value>::new(vec![(serde_json::Value::from(42_i64), { let __rh_tuple = (x).clone(); __rh_tuple.map(|v| serde_json::to_value(v).expect("tuple component")) })])
    }

    pub fn maybe(&self, x: Option<U>) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::to_value((x).clone()).expect("tuple component"), ("x").to_string()))
    }

    pub fn mapping(&self, x: std::collections::HashMap<String, U>) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::to_value((x).clone()).expect("tuple component"), ("x").to_string()))
    }

    pub fn typed(&self, x: U) -> TupleRead<serde_json::Value> {
        TupleRead::<serde_json::Value>::new((serde_json::to_value((x).clone()).expect("tuple component"), ("x").to_string()))
    }

    pub fn mixed(&self, x: U) -> LocalTuple<serde_json::Value> {
        LocalTuple::<serde_json::Value>::new((serde_json::to_value((x).clone()).expect("tuple component"), serde_json::Value::from(("x").to_string())))
    }
}
#[derive(Clone, Default)]
pub struct TupleArrays<T> {
    pub item: Vec<(Vec<T>, String)>,
}

impl<T: Clone> TupleArrays<T> {
    pub fn new(item: Vec<(Vec<T>, String)>) -> Self {
        let mut item: Vec<(Vec<T>, String)> = item;
        Self { item }
    }
}
#[derive(Clone, Default)]
pub struct PairSink<T> {
    pub a: (Vec<T>, String),
    pub b: (Vec<T>, String),
}

impl<T: Clone> PairSink<T> {
    pub fn new(a: (Vec<T>, String), b: (Vec<T>, String)) -> Self {
        let mut a: (Vec<T>, String) = a;
        let mut b: (Vec<T>, String) = b;
        Self { a, b }
    }
}
#[derive(Clone, Default)]
pub struct TupleSource<U> {
    pub pair: (Vec<U>, String),
}

impl<U: Clone + serde::Serialize> TupleSource<U> {
    pub fn widen(&self, xs: Vec<U>) -> PairSink<serde_json::Value> {
        PairSink::<serde_json::Value>::new(({ let __rh_tuple = (xs.clone()).clone(); __rh_tuple.into_iter().map(|v| serde_json::to_value(v).expect("tuple component")).collect::<Vec<_>>() }, ("a").to_string()), ({ let __rh_tuple = (xs.clone()).clone(); __rh_tuple.into_iter().map(|v| serde_json::to_value(v).expect("tuple component")).collect::<Vec<_>>() }, ("b").to_string()))
    }

    pub fn list(&self, xs: Vec<U>) -> PairSink<serde_json::Value> {
        PairSink::<serde_json::Value>::new(({ let __rh_tuple = (xs).clone(); __rh_tuple.into_iter().map(|v| serde_json::to_value(v).expect("tuple component")).collect::<Vec<_>>() }, ("a").to_string()), (vec![serde_json::Value::from("x")], ("a").to_string()))
    }

    pub fn direct(&self) -> PairSink<serde_json::Value> {
        PairSink::<serde_json::Value>::new({ let __rh_tuple = (self.pair).clone(); (__rh_tuple.0.into_iter().map(|v| serde_json::to_value(v).expect("tuple component")).collect::<Vec<_>>(), __rh_tuple.1) }, (vec![serde_json::Value::from("x")], ("a").to_string()))
    }

    pub fn new(pair: (Vec<U>, String)) -> Self {
        let mut pair: (Vec<U>, String) = pair;
        Self { pair }
    }

    pub fn select(&self, flag: bool) -> TupleArrays<serde_json::Value> {
        TupleArrays::<serde_json::Value>::new(vec![if flag { { let __rh_tuple = (self.pair).clone(); (__rh_tuple.0.into_iter().map(|v| serde_json::to_value(v).expect("tuple component")).collect::<Vec<_>>(), __rh_tuple.1) } } else { (vec![serde_json::Value::from("x")], ("a").to_string()) }])
    }
}
#[derive(Clone, Default)]
pub struct Sink<T> {
    _marker: std::marker::PhantomData<fn() -> (T,)>,
}

impl<T: Clone> Sink<T> {
    pub fn echo(&self, value: T) -> T {
        value
    }
}
#[derive(Clone, Default)]
pub struct Holder<T> {
    pub item: (T, String),
}

impl<T: Clone> Holder<T> {
    pub fn new(item: (T, String)) -> Self {
        let mut item: (T, String) = item;
        Self { item }
    }
}
#[derive(Clone, Default)]
pub struct BoundCaller<A, B, C> {
    _marker: std::marker::PhantomData<fn() -> (A, B, C,)>,
}

impl<A: Clone + serde::Serialize, B: Clone + serde::Serialize, C: Clone + serde::de::DeserializeOwned> BoundCaller<A, B, C> {
    pub fn wrap(&self, x: A) -> Holder<serde_json::Value> {
        Holder::<serde_json::Value>::new((serde_json::to_value((x).clone()).expect("tuple component"), ("x").to_string()))
    }

    pub fn forward(&self, sink: Sink<serde_json::Value>, x: B) -> serde_json::Value {
        sink.echo(serde_json::to_value((x).clone()).expect("tuple component"))
    }

    pub fn recover(&self, pair: serde_json::Value) -> TupleStore<serde_json::Value, C> {
        TupleStore::<serde_json::Value, C>::new(vec![serde_json::from_value::<(serde_json::Value, Option<C>)>((pair).clone()).expect("RBS tuple")])
    }
}
pub struct TupleMaker;

impl TupleMaker {
    pub fn assigned(sink: Sink<(i64, String)>) -> (i64, String) {
        sink.echo({ let n = 42_i64; (n, ("x").to_string()) })
    }

    pub fn mixed(pair: (Vec<i64>, String)) -> TupleArrays<serde_json::Value> {
        TupleArrays::<serde_json::Value>::new(vec![{ let __rh_tuple = (pair).clone(); (__rh_tuple.0.into_iter().map(|v| serde_json::Value::from(v)).collect::<Vec<_>>(), __rh_tuple.1) }, (vec![serde_json::Value::from("x")], ("a").to_string())])
    }

    pub fn variant(pair: serde_json::Value) -> TupleStore<serde_json::Value, i64> {
        TupleStore::<serde_json::Value, i64>::new(vec![(serde_json::Value::from(42_i64), Some(7_i64)), serde_json::from_value::<(serde_json::Value, Option<i64>)>((pair).clone()).expect("RBS tuple")])
    }

    pub fn pick(pair: (i64, i64)) -> TupleStore<serde_json::Value, i64> {
        TupleStore::<serde_json::Value, i64>::new(vec![{ let __rh_tuple = (pair).clone(); (serde_json::Value::from(__rh_tuple.0), Some(__rh_tuple.1)) }, (serde_json::Value::from(true), None)])
    }
}
