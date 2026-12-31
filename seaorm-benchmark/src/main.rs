use sea_orm::{ConnectOptions, Database, TransactionTrait, entity::prelude::*};
use std::{hint::black_box, time::Instant};
const SEED: &str = include_str!("../seed.sql");
const SCHEMA: &str = include_str!("../db.sql");
macro_rules! run {
    ($name:expr, $expected:expr, $op:expr) => {{
        let rows=$op;
        let mut ids=rows.iter().map(|r|r.id).collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, $expected);
        for r in &rows {
            let j=r.id;
            assert_eq!(r.title,format!("Article {j}"));
            assert_eq!(r.subtitle,if j%3==0{None}else{Some(format!("Subtitle {j}"))});
            assert_eq!(r.published,j%2==1);
            assert_eq!(r.rank,if j<=20 {1} else if j<=220 {2} else {3+j%500});
        }
        let values:Vec<_>=rows.iter().map(|r| (r.id,&r.title,&r.subtitle,r.published,r.rank)).collect();
        for _ in 0..50 { black_box($op); }
        let mut times=vec![];
        let reps=if rows.len()>=100 {100} else {500};
        for _ in 0..7 {
            let start=Instant::now();
            for _ in 0..reps { black_box($op); }
            times.push(start.elapsed().as_secs_f64()*1e6/reps as f64);
        }
        println!("{}",serde_json::json!({"engine":$name,"rows":values,"us":times,"iterations":reps}));
    }}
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
    for key in [7218, 10001] {
        run!(
            "seaorm",
            if key == 7218 { vec![7218_i64] } else { vec![] },
            Entity::find()
                .filter(Column::Id.eq(black_box(key as i64)))
                .all(&db)
                .await
                .unwrap()
        );
    }
    for end in [1, 2] {
        run!(
            "seaorm",
            if end == 1 {
                (1..21).step_by(2).collect::<Vec<i64>>()
            } else {
                (21..221).step_by(2).collect::<Vec<i64>>()
            },
            Entity::find()
                .filter(Column::Rank.eq(black_box(end as i64)))
                .filter(Column::Published.eq(black_box(true)))
                .all(&db)
                .await
                .unwrap()
        );
    }
}
