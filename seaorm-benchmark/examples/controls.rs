use sea_orm::{ConnectOptions, Database, TransactionTrait, entity::prelude::*};
use std::{hint::black_box, time::Instant};
const SEED: &str = include_str!("../seed.sql");
const SCHEMA: &str = include_str!("../db.sql");
fn key(i: usize, vary: bool) -> i64 {
    if vary {
        1 + ((i * 193) % 1024) as i64
    } else {
        7218
    }
}
macro_rules! bench {
    ($name:expr,$case:expr,$i:ident,$op:expr) => {{
        for $i in 0..64 {black_box($op);}
        let mut times=vec![];
        let reps=if $case==3 {128} else {1024};
        for _ in 0..7 {
            let start=Instant::now();
            for $i in 0..reps {black_box($op);}
            times.push(start.elapsed().as_secs_f64()*1e6/reps as f64);
        }
        println!("{}",serde_json::json!({"engine":$name,"case":$case,"us":times,"iterations":reps}));
    }}
}
macro_rules! verify {
    ($rows:expr,$case:expr,$i:expr) => {{
        let rows = $rows;
        let ids: Vec<i64> = match $case {
            0 => vec![7218],
            1 => vec![],
            2 => (1..21).step_by(2).collect(),
            3 => (21..221).step_by(2).collect(),
            _ => vec![key($i, true)],
        };
        assert_eq!(rows.len(), ids.len());
        let mut got: Vec<i64> = rows.iter().map(|r| r.id).collect();
        got.sort_unstable();
        assert_eq!(got, ids);
        for r in &rows {
            let j = r.id;
            assert_eq!(r.title, format!("Article {j}"));
            assert_eq!(
                r.subtitle,
                if j % 3 == 0 {
                    None
                } else {
                    Some(format!("Subtitle {j}"))
                }
            );
            assert_eq!(r.published, j % 2 == 1);
            assert_eq!(
                r.rank,
                if j <= 20 {
                    1
                } else if j <= 220 {
                    2
                } else {
                    3 + j % 500
                }
            );
        }
    }};
}

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "entries")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub published: bool,
    pub rank: i64,
}
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}
impl ActiveModelBehavior for ActiveModel {}
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut opt = ConnectOptions::new("sqlite::memory:");
    opt.min_connections(1)
        .max_connections(1)
        .sqlx_logging(false);
    let pool = Database::connect(opt).await.unwrap();
    let db = pool.begin().await.unwrap();
    db.execute_unprepared(SCHEMA).await.unwrap();
    db.execute_unprepared(SEED).await.unwrap();
    use sea_orm::{DbBackend, FromQueryResult, QueryTrait, Statement, sqlx, sqlx::Row};
    let build = |case: usize, i: usize| match case {
        0 | 4 => Entity::find().filter(Column::Id.eq(black_box(key(i, case == 4)))),
        1 => Entity::find().filter(Column::Id.eq(black_box(10001i64))),
        _ => Entity::find()
            .filter(Column::Rank.eq(black_box(case as i64 - 1)))
            .filter(Column::Published.eq(black_box(true))),
    };
    let stmt = |case: usize, i: usize, sql: &str| {
        let v = match case {
            0 | 4 => vec![key(i, case == 4).into()],
            1 => vec![10001i64.into()],
            _ => vec![(case as i64 - 1).into(), true.into()],
        };
        Statement::from_sql_and_values(DbBackend::Sqlite, sql, v)
    };
    for case in 0..5 {
        let sql = build(case, 0).build(DbBackend::Sqlite).sql;
        eprintln!("{case} {sql}");
        for i in [0, 1, 77, 1023] {
            verify!(build(case, i).all(&db).await.unwrap(), case, i);
            verify!(
                Model::find_by_statement(stmt(case, i, &sql))
                    .all(&db)
                    .await
                    .unwrap(),
                case,
                i
            );
        }
        bench!("seaorm", case, i, build(case, i).all(&db).await.unwrap());
        bench!(
            "sea_prebuilt_sql",
            case,
            i,
            Model::find_by_statement(stmt(case, i, &sql))
                .all(&db)
                .await
                .unwrap()
        );
    }
    db.commit().await.unwrap();
    let mut conn = pool.get_sqlite_connection_pool().acquire().await.unwrap();
    eprintln!(
        "SQLite {}",
        sqlx::query_scalar::<_, String>("SELECT sqlite_version()")
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    );
    sqlx::query("BEGIN").execute(&mut *conn).await.unwrap();
    for case in 0..5 {
        let sql = build(case, 0).build(DbBackend::Sqlite).sql;
        let raw = |i: usize| {
            let q = sqlx::query(&sql);
            match case {
                0 | 4 => q.bind(black_box(key(i, case == 4))),
                1 => q.bind(black_box(10001i64)),
                _ => q.bind(black_box(case as i64 - 1)).bind(black_box(true)),
            }
        };
        let decode = |r: sqlx::sqlite::SqliteRow| Model {
            id: r.get(0),
            title: r.get(1),
            subtitle: r.get(2),
            published: r.get(3),
            rank: r.get(4),
        };
        for i in [0, 1, 77, 1023] {
            verify!(
                raw(i)
                    .fetch_all(&mut *conn)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(decode)
                    .collect::<Vec<_>>(),
                case,
                i
            );
        }
        bench!(
            "sqlx_models",
            case,
            i,
            raw(i)
                .fetch_all(&mut *conn)
                .await
                .unwrap()
                .into_iter()
                .map(decode)
                .collect::<Vec<_>>()
        );
        bench!(
            "sqlx_rows",
            case,
            i,
            raw(i).fetch_all(&mut *conn).await.unwrap()
        );
    }
}
