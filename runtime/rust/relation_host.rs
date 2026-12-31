// SQLite host for the typed read. The model lowerer already supplies
// projection order, the table name and the matching statement reader.
use crate::db::Db;

#[derive(Clone, Default)]
pub struct ModelDescriptor<M> {
    table: String,
    columns: String,
    read: Option<fn(&str) -> Vec<M>>,
}

impl<M> ModelDescriptor<M> {
    fn _table_sql(&self) -> String {
        self.table.clone()
    }
    fn _columns_sql(&self) -> String {
        self.columns.clone()
    }
    fn _hydrate_all(&self, sql: String) -> Vec<M> {
        self.read.expect("missing model descriptor")(&sql)
    }
}

struct ActiveRecord;
impl ActiveRecord {
    fn adapter() -> Self {
        Self
    }
    fn escape_value(&self, value: i64) -> String {
        Db::escape_int(value)
    }
    fn quote_column_name(&self, name: String) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

macro_rules! bind_model {
    ($model:ty) => {
        impl $model {
            pub fn r#where(condition: &str, args: Vec<i64>) -> Relation<Self> {
                Relation::new(ModelDescriptor {
                    table: Self::_table_sql(),
                    columns: Self::_columns_sql(),
                    read: Some(Self::_hydrate_all),
                })
                .r#where(condition, args)
            }
        }
    };
}
