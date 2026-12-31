# Rails and generated Rust queries

These are the 77 anonymized cases from the broader prototype. The separate [four-read pilot](README.md) measures the narrower Rust draft. The timings are median microseconds per model call. The same Rust caller runs against both providers when supported.

## 01. Scope, scalar or list, then exclude self

Rails **90.27 µs** | Shared Rust **20.74 µs** | Native Rust **3.77 µs**

```ruby
class Article < ApplicationRecord
  scope :lol, -> { where(lol: true) }

  def get_first(id_or_ids)
    Article.lol.where(id: id_or_ids).where.not(id: self.id).first
  end
end
```

```rust
pub fn lol() -> Relation<Article> {
    Article::r#where(std::collections::HashMap::from([("lol", true)]))
}

pub fn get_first(&self, id_or_ids: serde_json::Value) -> Option<Article> {
    Article::lol().r#where(std::collections::HashMap::from([("id", id_or_ids)])).where_not(std::collections::HashMap::from([("id", self.id())])).first()
}
```

## 02. Exclude self after a named non-null scope

Rails **86.61 µs** | Shared Rust **16.56 µs** | Native Rust **3.70 µs**

```ruby
class Article < ApplicationRecord
  scope :we, -> { where.not(name: nil) }

  def find_by_id_or_ids(id_or_ids)
    Article.we.where(id: id_or_ids).where.not(id: self.id).first
  end
end
```

```rust
pub fn we() -> Relation<Article> {
    Article::where_not(std::collections::HashMap::from([("name", serde_json::Value::Null)]))
}

pub fn find_by_id_or_ids(&self, id_or_ids: serde_json::Value) -> Option<Article> {
    Article::we().r#where(std::collections::HashMap::from([("id", id_or_ids)])).where_not(std::collections::HashMap::from([("id", self.id())])).first()
}
```

## 03. Second record in a filtered relation

Rails **56.32 µs** | Shared Rust **24.39 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(ids)
    Article.where(id: ids).order(:id).second
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> Option<Article> {
    Article::r#where(std::collections::HashMap::from([("id", ids)])).order("id").second()
}
```

The handwritten Rust provider does not support `second` in this case.

## 04. Take one ordered record

Rails **51.07 µs** | Shared Rust **30.94 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(ids)
    Article.where(id: ids).order(:id).take
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> Option<Article> {
    Article::r#where(std::collections::HashMap::from([("id", ids)])).order("id").take()
}
```

The handwritten Rust provider does not support `take` in this case.

## 05. Last matching record

Rails **54.02 µs** | Shared Rust **33.00 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(ids)
    Article.where(id: ids).order(:id).last
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> Option<Article> {
    Article::r#where(std::collections::HashMap::from([("id", ids)])).order("id").last()
}
```

The handwritten Rust provider does not support `last` in this case.

## 06. Parents with no notes

Rails **100.06 µs** | Shared Rust **47.98 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    Article.where.missing(:notes).order(:id).ids
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::where_missing("notes").order("id").ids()
}
```

The handwritten Rust provider does not support `associations` in this case.

## 07. Parents with matching notes

Rails **94.34 µs** | Shared Rust **35.37 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    Article.where.associated(:notes).order(:id).ids
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::where_associated("notes").order("id").ids()
}
```

The handwritten Rust provider does not support `associations` in this case.

## 08. Two maps and a null terminal filter

Rails **100.71 µs** | Shared Rust **17.73 µs** | Native Rust **4.39 µs**

```ruby
class Article < ApplicationRecord
  scope :named_scope, -> { where.not(id: nil) }

  def query_rows(ids)
    Article.named_scope.where(id: ids).where(name: nil).first
  end
end
```

```rust
pub fn named_scope() -> Relation<Article> {
    Article::where_not(std::collections::HashMap::from([("id", serde_json::Value::Null)]))
}

pub fn query_rows(&self, ids: serde_json::Value) -> Option<Article> {
    Article::named_scope().r#where(std::collections::HashMap::from([("id", ids)])).r#where(std::collections::HashMap::from([("name", serde_json::Value::Null)])).first()
}
```

## 09. Single equality

Rails **53.41 µs** | Shared Rust **7.70 µs** | Native Rust **1.32 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(key)
    Article.where(id: key).count
  end
end
```

```rust
pub fn query_rows(&self, key: serde_json::Value) -> i64 {
    Article::r#where(std::collections::HashMap::from([("id", key)])).count()
}
```

## 10. Independent branches after a read

Rails **197.29 µs** | Shared Rust **30.05 µs** | Native Rust **5.86 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    rows = Article.where(lol: true)
    before = rows.count
    left = rows.where(group_id: 1)
    right = rows.where(group_id: 2)
    [before, left.count, right.count, rows.count]
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    let rows = Article::r#where(std::collections::HashMap::from([("lol", true)]));
    let before = rows.count();
    let left = rows.r#where(std::collections::HashMap::from([("group_id", 1_i64)]));
    let right = rows.r#where(std::collections::HashMap::from([("group_id", 2_i64)]));
    vec![before, left.count(), right.count(), rows.count()]
}
```

## 11. Boolean scope with exclusions

Rails **77.61 µs** | Shared Rust **19.28 µs**

```ruby
class Article < ApplicationRecord
  scope :enabled, -> { where(lol: true) }

  def query_rows(excluded)
    Article.enabled.where.not(id: excluded).order(:id).pluck(:id)
  end
end
```

```rust
pub fn enabled() -> Relation<Article> {
    Article::r#where(std::collections::HashMap::from([("lol", true)]))
}

pub fn query_rows(&self, excluded: serde_json::Value) -> Vec<i64> {
    Article::enabled().where_not(std::collections::HashMap::from([("id", excluded)])).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 12. Duplicate check with two binds

Rails **45.76 µs** | Shared Rust **3.67 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(label)
    Article.where("id <> ? AND name = ?", id, label).exists?
  end
end
```

```rust
pub fn query_rows(&self, label: serde_json::Value) -> bool {
    Article::where_sql("id <> ? AND name = ?", [self.id().into(), label]).exists_pred()
}
```

The handwritten Rust provider does not support `where_sql` in this case.

## 13. Optional filter on an existing relation

Rails **56.99 µs** | Shared Rust **9.94 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(maximum)
    rows = Article.where(lol: true)
    rows = rows.where("score < ?", maximum) unless maximum.nil?
    rows.count
  end
end
```

```rust
pub fn query_rows(&self, maximum: serde_json::Value) -> i64 {
    let mut rows = Article::r#where(std::collections::HashMap::from([("lol", true)]));
    if maximum.is_null() { ; } else { rows = rows.where_sql("score < ?", [maximum]); };
    rows.count()
}
```

The handwritten Rust provider does not support `where_sql` in this case.

## 14. Two independent optional filters

Rails **66.49 µs** | Shared Rust **21.75 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(filter_more, other_query)
    rows = Article.where(lol: true)
    if filter_more
      rows = rows.where(group_id: 1)
    end
    rows = rows.where(name: "Beta") if other_query
    rows.order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self, filter_more: serde_json::Value, other_query: serde_json::Value) -> Vec<i64> {
    let mut rows = Article::r#where(std::collections::HashMap::from([("lol", true)]));
    if !matches!(filter_more, serde_json::Value::Null | serde_json::Value::Bool(false)) { rows = rows.r#where(std::collections::HashMap::from([("group_id", 1_i64)])); };
    if !matches!(other_query, serde_json::Value::Null | serde_json::Value::Bool(false)) { rows = rows.r#where(std::collections::HashMap::from([("name", "Beta")])); };
    rows.order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 15. First enabled article after an optional filter

Rails **79.93 µs** | Shared Rust **13.53 µs** | Native Rust **3.09 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(category)
    articles = Article.where(lol: true)
    articles = articles.where(group_id: category) if category
    articles.first
  end
end
```

```rust
pub fn query_rows(&self, category: serde_json::Value) -> Option<Article> {
    let mut articles = Article::r#where(std::collections::HashMap::from([("lol", true)]));
    if !matches!(category, serde_json::Value::Null | serde_json::Value::Bool(false)) { articles = articles.r#where(std::collections::HashMap::from([("group_id", category)])); };
    articles.first()
}
```

## 16. Look up a row by a converted request value

Rails **64.91 µs** | Shared Rust **9.86 µs** | Native Rust **2.58 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(category)
    Article.where(name: category.to_s).first
  end
end
```

```rust
pub fn query_rows(&self, category: serde_json::Value) -> Option<Article> {
    Article::r#where(std::collections::HashMap::from([("name", category.to_text())])).first()
}
```

## 17. Optional numeric request parameter

Rails **78.08 µs** | Shared Rust **12.59 µs** | Native Rust **3.13 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(category)
    articles = Article.where(lol: true)
    articles = articles.where(group_id: category.to_i) if category.present?
    articles.first
  end
end
```

```rust
pub fn query_rows(&self, category: serde_json::Value) -> Option<Article> {
    let mut articles = Article::r#where(std::collections::HashMap::from([("lol", true)]));
    if category.is_present() { articles = articles.r#where(std::collections::HashMap::from([("group_id", category.to_integer())])); };
    articles.first()
}
```

## 18. Independent category and exclusion filters

Rails **86.64 µs** | Shared Rust **16.45 µs** | Native Rust **4.02 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(category, excluded)
    articles = Article.where(lol: true)
    articles = articles.where(group_id: category) if category.present?
    articles = articles.where.not(id: excluded) if excluded.present?
    articles.first
  end
end
```

```rust
pub fn query_rows(&self, category: serde_json::Value, excluded: serde_json::Value) -> Option<Article> {
    let mut articles = Article::r#where(std::collections::HashMap::from([("lol", true)]));
    if category.is_present() { articles = articles.r#where(std::collections::HashMap::from([("group_id", category)])); };
    if excluded.is_present() { articles = articles.where_not(std::collections::HashMap::from([("id", excluded)])); };
    articles.first()
}
```

## 19. Guarded lower bound followed by an ID list

Rails **85.07 µs** | Shared Rust **22.06 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(minimum, first_id, second_id)
    rows = Article.where(lol: true)
    rows = rows.where("group_id >= ?", minimum.to_i) if minimum.present?
    rows = rows.where(id: [first_id, second_id])
    rows.order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self, minimum: serde_json::Value, first_id: serde_json::Value, second_id: serde_json::Value) -> Vec<i64> {
    let mut rows = Article::r#where(std::collections::HashMap::from([("lol", true)]));
    if minimum.is_present() { rows = rows.where_sql("group_id >= ?", [minimum.to_integer().into()]); };
    rows = rows.r#where(std::collections::HashMap::from([("id", vec![first_id, second_id])]));
    rows.order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `where_sql` in this case.

## 20. Read totals before and after a filter

Rails **101.15 µs** | Shared Rust **14.21 µs** | Native Rust **2.78 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(category)
    articles = Article.where(lol: true)
    total = articles.count
    articles = articles.where(group_id: category) if category.present?
    [total, articles.count]
  end
end
```

```rust
pub fn query_rows(&self, category: serde_json::Value) -> Vec<i64> {
    let mut articles = Article::r#where(std::collections::HashMap::from([("lol", true)]));
    let total = articles.count();
    if category.is_present() { articles = articles.r#where(std::collections::HashMap::from([("group_id", category)])); };
    vec![total, articles.count()]
}
```

## 21. First match without a named scope

Rails **70.04 µs** | Shared Rust **8.88 µs** | Native Rust **2.75 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(group)
    Article.where(group_id: group).first
  end
end
```

```rust
pub fn query_rows(&self, group: serde_json::Value) -> Option<Article> {
    Article::r#where(std::collections::HashMap::from([("group_id", group)])).first()
}
```

## 22. Filter and pluck a single column

Rails **44.81 µs** | Shared Rust **11.84 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(value)
    Article.where(name: value).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self, value: serde_json::Value) -> Vec<i64> {
    Article::r#where(std::collections::HashMap::from([("name", value)])).pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 23. Return a partially filtered relation

Rails **61.79 µs** | Shared Rust **17.75 µs**

```ruby
class Article < ApplicationRecord
  def filtered_rows(enabled)
    rows = Article.where(lol: true)
    rows = rows.where(group_id: 1) if enabled
    rows
  end

  def query_rows(enabled)
    filtered_rows(enabled).order(:id).pluck(:id)
  end
end
```

```rust
pub fn filtered_rows(&self, enabled: serde_json::Value) -> Relation<Article> {
    let mut rows = Article::r#where(std::collections::HashMap::from([("lol", true)]));
    if !matches!(enabled, serde_json::Value::Null | serde_json::Value::Bool(false)) { rows = rows.r#where(std::collections::HashMap::from([("group_id", 1_i64)])); };
    rows
}

pub fn query_rows(&self, enabled: serde_json::Value) -> Vec<i64> {
    self.filtered_rows(enabled).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 24. Pass a lazy query through two helpers

Rails **67.73 µs** | Shared Rust **19.86 µs**

```ruby
class Article < ApplicationRecord
  def enabled_rows(group)
    grouped_rows(group).where(lol: true)
  end

  def grouped_rows(group)
    Article.where(group_id: group)
  end

  def query_rows(group)
    enabled_rows(group).order(:id).pluck(:id)
  end
end
```

```rust
pub fn enabled_rows(&self, group: serde_json::Value) -> Relation<Article> {
    self.grouped_rows(group).r#where(std::collections::HashMap::from([("lol", true)]))
}

pub fn grouped_rows(&self, group: serde_json::Value) -> Relation<Article> {
    Article::r#where(std::collections::HashMap::from([("group_id", group)]))
}

pub fn query_rows(&self, group: serde_json::Value) -> Vec<i64> {
    self.enabled_rows(group).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 25. Reuse a relation returned by a helper

Rails **112.69 µs** | Shared Rust **29.57 µs**

```ruby
class Article < ApplicationRecord
  def helper(group)
    Article.where(group_id: group)
  end

  def query_rows(group)
    base = helper(group)
    [base.where(lol: true).order(:id).pluck(:id), base.order(:id).pluck(:id)]
  end
end
```

```rust
pub fn helper(&self, group: serde_json::Value) -> Relation<Article> {
    Article::r#where(std::collections::HashMap::from([("group_id", group)]))
}

pub fn query_rows(&self, group: serde_json::Value) -> Vec<Vec<i64>> {
    let base = self.helper(group);
    vec![base.r#where(std::collections::HashMap::from([("lol", true)])).order("id").pluck::<i64>("id"), base.order("id").pluck::<i64>("id")]
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 26. Change the data after the helper returns

Rails **116.80 µs** | Shared Rust **22.83 µs**

```ruby
class Article < ApplicationRecord
  def helper(group)
    Article.where(group_id: group)
  end

  def query_rows(group)
    base = helper(group)
    changed = Article.where(id: 5).update_all(group_id: 2)
    base.order(:id).pluck(:id)
  end
end
```

```rust
pub fn helper(&self, group: serde_json::Value) -> Relation<Article> {
    Article::r#where(std::collections::HashMap::from([("group_id", group)]))
}

pub fn query_rows(&self, group: serde_json::Value) -> Vec<i64> {
    let base = self.helper(group);
    let changed = Article::r#where(std::collections::HashMap::from([("id", 5_i64)])).update_all(std::collections::HashMap::from([("group_id", 2_i64)]));
    base.order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `update_all` in this case.

## 27. Build a relation inside a service object

Rails **67.14 µs** | Shared Rust **20.02 µs**

```ruby
class ArticleFilter
  def initialize
    @rows = Article.all
  end

  def keep_enabled
    @rows = @rows.where(lol: true)
    self
  end

  def in_group(group)
    @rows = @rows.where(group_id: group)
    self
  end

  def ids
    @rows.order(:id).pluck(:id)
  end
end


class Article < ApplicationRecord
  def query_rows(group)
    ArticleFilter.new.keep_enabled.in_group(group).ids
  end
end
```

```rust
pub struct ArticleFilter {
    rows: Relation<Article>,
}

impl ArticleFilter {
    pub fn new() -> Self {
        let mut rows = Article::all_relation();
        Self { rows }
    }
    pub fn keep_enabled(&mut self) -> &mut Self {
        self.rows = self.rows.r#where(std::collections::HashMap::from([("lol", true)]));
        self
    }
    pub fn in_group(&mut self, group: serde_json::Value) -> &mut Self {
        self.rows = self.rows.r#where(std::collections::HashMap::from([("group_id", group)]));
        self
    }
    pub fn ids(&self) -> Vec<i64> {
        self.rows.order("id").pluck::<i64>("id")
    }
}

pub fn query_rows(&self, group: serde_json::Value) -> Vec<i64> {
    ArticleFilter::new().keep_enabled().in_group(group).ids()
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 28. Return the filtered relation to the caller

Rails **70.70 µs** | Shared Rust **21.54 µs**

```ruby
class ArticleFilter
  def initialize
    @rows = Article.all
  end

  def keep_enabled
    @rows = @rows.where(lol: true)
    self
  end

  def in_group(group)
    @rows = @rows.where(group_id: group)
    self
  end

  def all
    @rows.distinct
  end
end


class Article < ApplicationRecord
  def query_rows(group)
    filters = ArticleFilter.new
    filters.keep_enabled.in_group(group)
    filters.all.order(:id).pluck(:id)
  end
end
```

```rust
pub struct ArticleFilter {
    rows: Relation<Article>,
}

impl ArticleFilter {
    pub fn new() -> Self {
        let mut rows = Article::all_relation();
        Self { rows }
    }
    pub fn keep_enabled(&mut self) -> &mut Self {
        self.rows = self.rows.r#where(std::collections::HashMap::from([("lol", true)]));
        self
    }
    pub fn in_group(&mut self, group: serde_json::Value) -> &mut Self {
        self.rows = self.rows.r#where(std::collections::HashMap::from([("group_id", group)]));
        self
    }
    pub fn all(&self) -> Relation<Article> {
        self.rows.distinct()
    }
}

pub fn query_rows(&self, group: serde_json::Value) -> Vec<i64> {
    let mut filters = ArticleFilter::new();
    filters.keep_enabled().in_group(group);
    filters.all().order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 29. Conditionally apply a service filter

Rails **65.69 µs** | Shared Rust **18.64 µs**

```ruby
class ArticleFilter
  def initialize
    @rows = Article.all
  end

  def keep_enabled
    @rows = @rows.where(lol: true)
    self
  end

  def in_group(group)
    @rows = @rows.where(group_id: group)
    self
  end

  def all
    @rows
  end
end


class Article < ApplicationRecord
  def query_rows(enabled, group)
    filters = ArticleFilter.new
    filters.keep_enabled if enabled
    filters.in_group(group)
    filters.all.order(:id).pluck(:id)
  end
end
```

```rust
pub struct ArticleFilter {
    rows: Relation<Article>,
}

impl ArticleFilter {
    pub fn new() -> Self {
        let mut rows = Article::all_relation();
        Self { rows }
    }
    pub fn keep_enabled(&mut self) -> &mut Self {
        self.rows = self.rows.r#where(std::collections::HashMap::from([("lol", true)]));
        self
    }
    pub fn in_group(&mut self, group: serde_json::Value) -> &mut Self {
        self.rows = self.rows.r#where(std::collections::HashMap::from([("group_id", group)]));
        self
    }
    pub fn all(&self) -> Relation<Article> {
        self.rows.clone()
    }
}

pub fn query_rows(&self, enabled: serde_json::Value, group: serde_json::Value) -> Vec<i64> {
    let mut filters = ArticleFilter::new();
    if !matches!(enabled, serde_json::Value::Null | serde_json::Value::Bool(false)) { filters.keep_enabled(); };
    filters.in_group(group);
    filters.all().order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 30. Relation carried across filter methods

Rails **69.48 µs** | Shared Rust **21.09 µs**

```ruby
class Article < ApplicationRecord
  def keep_enabled
    @rows = @rows.where(lol: true)
    self
  end

  def in_group(group)
    @rows = @rows.where(group_id: group)
    self
  end

  def query_rows(group)
    @rows = Article.all
    keep_enabled.in_group(group)
    @rows.order(:id).pluck(:id)
  end
end
```

```rust
pub struct ArticleQueryState {
    rows: Relation<Article>,
}

impl ArticleQueryState {
    pub fn new() -> Self {
        let mut rows = Article::all_relation();
        Self { rows }
    }
    pub fn keep_enabled(&mut self) -> &mut Self {
        self.rows = self.rows.r#where(std::collections::HashMap::from([("lol", true)]));
        self
    }
    pub fn in_group(&mut self, group: serde_json::Value) -> &mut Self {
        self.rows = self.rows.r#where(std::collections::HashMap::from([("group_id", group)]));
        self
    }
    pub fn rows(&self) -> Relation<Article> {
        self.rows.clone()
    }
}

pub fn query_rows(&self, group: serde_json::Value) -> Vec<i64> {
    let mut state = ArticleQueryState::new();
    state.keep_enabled().in_group(group);
    state.rows().order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 31. Negate a conjunction

Rails **66.02 µs** | Shared Rust **15.86 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.where.not(lol: true, group_id: 1).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::where_not(std::collections::HashMap::from([("lol", serde_json::Value::from(true)), ("group_id", serde_json::Value::from(1_i64))])).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 32. Exclude IDs from a projected subquery

Rails **90.85 µs** | Shared Rust **21.32 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    blocked = Note.where(flagged: true).select(:article_id)
    Article.where.not(id: blocked).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    let blocked = Note::r#where(std::collections::HashMap::from([("flagged", true)])).select("article_id");
    Article::where_not(std::collections::HashMap::from([("id", blocked.clone())])).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `select` in this case.

## 33. Visibility exception inside an OR

Rails **82.46 µs** | Shared Rust **24.96 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(group)
    visible = Article.where(lol: true).or(Article.where(group_id: group))
    visible.where("score >= ?", 0).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self, group: serde_json::Value) -> Vec<i64> {
    let visible = Article::r#where(std::collections::HashMap::from([("lol", true)])).or(&Article::r#where(std::collections::HashMap::from([("group_id", group)])));
    visible.where_sql("score >= ?", [0_i64.into()]).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `or` in this case.

## 34. Open-ended range

Rails **58.48 µs** | Shared Rust **14.03 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(start)
    Article.where(score: start..).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self, start: serde_json::Value) -> Vec<i64> {
    Article::r#where(std::collections::HashMap::from([("score", start..)])).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 35. Scope combining a flag and a null check

Rails **73.51 µs** | Shared Rust **22.22 µs**

```ruby
class Article < ApplicationRecord
  scope :available, -> { where(lol: true).or(where(name: nil)) }

  def query_rows
    Article.available.order(:id).pluck(:id)
  end
end
```

```rust
pub fn available() -> Relation<Article> {
    Article::r#where(std::collections::HashMap::from([("lol", true)])).or(&Article::r#where(std::collections::HashMap::from([("name", serde_json::Value::Null)])))
}

pub fn query_rows(&self) -> Vec<i64> {
    Article::available().order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `or` in this case.

## 36. Replace an inherited order

Rails **48.93 µs** | Shared Rust **8.06 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.order(:id).reorder(id: :desc).limit(2).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::order("id").reorder_by([("id", "desc")]).limit(2_i64).pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `reorder_by` in this case.

## 37. Parameterized text search

Rails **51.32 µs** | Shared Rust **7.46 µs**

```ruby
class Article < ApplicationRecord
  scope :matching, ->(term) { where("name LIKE ?", "%#{term}%") }

  def query_rows(term)
    Article.matching(term).order(:id).pluck(:id)
  end
end
```

```rust
pub fn matching(term: serde_json::Value) -> Relation<Article> {
    Article::where_sql("name LIKE ?", [format!("%{}%", term.ruby_to_s()).into()])
}

pub fn query_rows(&self, term: serde_json::Value) -> Vec<i64> {
    Article::matching(term).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 38. Filtered bulk update

Rails **137.27 µs** | Shared Rust **29.42 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    changed = Article.where(lol: true).where.not(group_id: 1).update_all(score: 20)
    [changed, Article.where(score: 20).order(:id).pluck(:id)]
  end
end
```

```rust
pub fn query_rows(&self) -> (i64, Vec<i64>) {
    let changed = Article::r#where(std::collections::HashMap::from([("lol", true)])).where_not(std::collections::HashMap::from([("group_id", 1_i64)])).update_all(std::collections::HashMap::from([("score", 20_i64)]));
    (changed, Article::r#where(std::collections::HashMap::from([("score", 20_i64)])).order("id").pluck::<i64>("id"))
}
```

The handwritten Rust provider does not support `update_all` in this case.

## 39. Find or create within an association

Rails **549.17 µs** | Shared Rust **85.79 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    child = notes.where(flagged: true).first_or_create
    other = Article.find(2)
    created = other.notes.where(flagged: false).first_or_create
    again = other.notes.where(flagged: false).first_or_create
    [child.id, created.article_id, created.id == again.id]
  end
end
```

```rust
pub fn query_rows(&self) -> (i64, Option<i64>, bool) {
    let child = self.notes_relation().r#where(std::collections::HashMap::from([("flagged", true)])).first_or_create();
    let other = Article::find(2_i64);
    let created = other.notes_relation().r#where(std::collections::HashMap::from([("flagged", false)])).first_or_create();
    let again = other.notes_relation().r#where(std::collections::HashMap::from([("flagged", false)])).first_or_create();
    (child.id(), created.article_id(), created.id() == again.id())
}
```

The handwritten Rust provider does not support `first_or_create` in this case.

## 40. Two model types in one query path

Rails **139.25 µs** | Shared Rust **23.64 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    [Article.where(group_id: 1).order(:id).to_a, Note.where(article_id: 1).order(:id).to_a]
  end
end
```

```rust
pub fn query_rows(&self) -> (Vec<Article>, Vec<Note>) {
    (Article::r#where(std::collections::HashMap::from([("group_id", 1_i64)])).order("id").to_a(), Note::r#where(std::collections::HashMap::from([("article_id", 1_i64)])).order("id").to_a())
}
```

The handwritten Rust provider does not support `order` in this case.

## 41. List containing nil

Rails **44.13 µs** | Shared Rust **25.02 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(values)
    Article.where(name: values).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self, values: serde_json::Value) -> Vec<i64> {
    Article::r#where(std::collections::HashMap::from([("name", values)])).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 42. Control with a literal filter

Rails **70.91 µs** | Shared Rust **9.32 µs** | Native Rust **2.83 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.where(score: 5).first
  end
end
```

```rust
pub fn query_rows(&self) -> Option<Article> {
    Article::r#where(std::collections::HashMap::from([("score", 5_i64)])).first()
}
```

## 43. Control with a direct finder

Rails **22.92 µs** | Shared Rust **8.27 µs** | Native Rust **2.82 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.find_by(id: 4)
  end
end
```

```rust
pub fn query_rows(&self) -> Option<Article> {
    Article::find_by(std::collections::HashMap::from([("id", 4_i64)]))
}
```

## 44. Inner join with repeated parents

Rails **159.83 µs** | Shared Rust **51.38 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    rows = Article.joins(:notes).where(notes: { flagged: true }).order(:id)
    [rows.pluck(:id), rows.distinct.pluck(:id)]
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<Vec<i64>> {
    let rows = Article::joins("notes").r#where(std::collections::HashMap::from([("notes", std::collections::HashMap::from([("flagged", true)]))])).order("id");
    vec![rows.pluck::<i64>("id"), rows.distinct().pluck::<i64>("id")]
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 45. Parents without children

Rails **95.78 µs** | Shared Rust **47.39 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    Article.left_outer_joins(:notes).where(notes: { id: nil }).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::left_outer_joins("notes").r#where(std::collections::HashMap::from([("notes", std::collections::HashMap::from([("id", serde_json::Value::Null)]))])).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 46. Preloaded children after a database change

Rails **281.10 µs** | Shared Rust **89.47 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    rows = Article.includes(:notes).order(:id).to_a
    Note.delete_all
    rows.map { |row| row.notes.map { |note| note.id }.sort }
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<Vec<i64>> {
    let rows = Article::includes("notes").order("id").to_a();
    Note::delete_all();
    rows.clone().into_iter().map(|row| { let mut values = row.notes().into_iter().map(|note| note.id()).collect::<Vec<_>>(); values.sort(); values }).collect::<Vec<_>>()
}
```

The handwritten Rust provider does not support `includes` in this case.

## 47. Bound minimum group size

Rails **54.05 µs** | Shared Rust **8.78 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(minimum)
    Article.group(:group_id).having("COUNT(*) >= ?", minimum).order(:group_id).pluck(:group_id)
  end
end
```

```rust
pub fn query_rows(&self, minimum: serde_json::Value) -> Vec<Option<i64>> {
    Article::group("group_id").having("COUNT(*) >= ?", [minimum]).order("group_id").pluck::<Option<i64>>("group_id")
}
```

The handwritten Rust provider does not support `having` in this case.

## 48. Update two columns and verify every row

Rails **117.33 µs** | Shared Rust **27.07 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    changed = Article.where(lol: false).update_all(name: "Reviewed", score: 20)
    [changed, Article.order(:id).pluck(:name, :score)]
  end
end
```

```rust
pub fn query_rows(&self) -> (i64, Vec<(Option<String>, Option<i64>)>) {
    let changed = Article::r#where(std::collections::HashMap::from([("lol", false)])).update_all(std::collections::HashMap::from([("name", serde_json::Value::from("Reviewed")), ("score", serde_json::Value::from(20_i64))]));
    (changed, Article::order("id").pluck::<(Option<String>, Option<i64>)>(["name", "score"]))
}
```

The handwritten Rust provider does not support `update_all` in this case.

## 49. Delete a filtered subset

Rails **112.57 µs** | Shared Rust **22.26 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    removed = Article.where(lol: true).where.not(group_id: 1).delete_all
    [removed, Article.order(:id).pluck(:id)]
  end
end
```

```rust
pub fn query_rows(&self) -> (i64, Vec<i64>) {
    let removed = Article::r#where(std::collections::HashMap::from([("lol", true)])).where_not(std::collections::HashMap::from([("group_id", 1_i64)])).delete_all();
    (removed, Article::order("id").pluck::<i64>("id"))
}
```

The handwritten Rust provider does not support `delete_all` in this case.

## 50. Read hydrated children after deletion

Rails **182.57 µs** | Shared Rust **61.10 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows(ids)
    rows = Article.preload(:notes).where(id: ids).order(:id).to_a
    Note.delete_all
    rows.map { |row| row.notes.to_a }
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> Vec<Vec<Note>> {
    let rows = Article::preload("notes").r#where(std::collections::HashMap::from([("id", ids)])).order("id").to_a();
    Note::delete_all();
    rows.clone().into_iter().map(|row| row.notes_relation().to_a()).collect::<Vec<_>>()
}
```

The handwritten Rust provider does not support `preload` in this case.

## 51. Explicit preload before deleting children

Rails **272.40 µs** | Shared Rust **86.72 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    rows = Article.preload(:notes).order(:id).to_a
    Note.delete_all
    rows.map { |row| row.notes.map { |note| note.id }.sort }
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<Vec<i64>> {
    let rows = Article::preload("notes").order("id").to_a();
    Note::delete_all();
    rows.clone().into_iter().map(|row| { let mut values = row.notes().into_iter().map(|note| note.id()).collect::<Vec<_>>(); values.sort(); values }).collect::<Vec<_>>()
}
```

The handwritten Rust provider does not support `preload` in this case.

## 52. String column with nullable values

Rails **40.04 µs** | Shared Rust **9.00 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.order(:id).pluck("name")
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<Option<String>> {
    Article::order("id").pluck::<Option<String>>("name")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 53. Qualified column from a joined table

Rails **74.63 µs** | Shared Rust **33.33 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    Article.joins(:notes).order(:id).pluck(notes: :article_id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<Option<i64>> {
    Article::joins("notes").order("id").pluck::<Option<i64>>("notes.article_id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 54. Mixed projection from an outer join

Rails **115.07 µs** | Shared Rust **57.71 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    Article.left_joins(:notes).order(:id).pluck(notes: [:article_id], articles: [:name, :id])
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<(Option<i64>, Option<String>, i64)> {
    Article::left_joins("notes").order("id").pluck::<(Option<i64>, Option<String>, i64)>(["notes.article_id", "articles.name", "articles.id"])
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 55. Non-null primary key on the optional side of a join

Rails **116.72 µs** | Shared Rust **50.57 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows(note_id)
    Article.left_joins(:notes).where(notes: { id: note_id }).order(:id).pluck(notes: [:id], articles: [:id])
  end
end
```

```rust
pub fn query_rows(&self, note_id: serde_json::Value) -> Vec<(Option<i64>, i64)> {
    Article::left_joins("notes").r#where(std::collections::HashMap::from([("notes", std::collections::HashMap::from([("id", note_id)]))])).order("id").pluck::<(Option<i64>, i64)>(["notes.id", "articles.id"])
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 56. Count a partial final page

Rails **58.87 µs** | Shared Rust **3.33 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.order(:id).limit(3).offset(4).count
  end
end
```

```rust
pub fn query_rows(&self) -> i64 {
    Article::order("id").limit(3_i64).offset(4_i64).count()
}
```

The handwritten Rust provider does not support `offset` in this case.

## 57. Reuse a list across sibling queries

Rails **110.40 µs** | Shared Rust **43.69 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(ids)
    rows = Article.where(id: ids).order(:id)
    [rows.where(lol: true).pluck(:id), rows.where(lol: false).pluck(:id)]
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> Vec<Vec<i64>> {
    let rows = Article::r#where(std::collections::HashMap::from([("id", ids)])).order("id");
    vec![rows.r#where(std::collections::HashMap::from([("lol", true)])).pluck::<i64>("id"), rows.r#where(std::collections::HashMap::from([("lol", false)])).pluck::<i64>("id")]
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 58. Batched children of a filtered page

Rails **174.37 µs** | Shared Rust **60.59 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows(ids)
    rows = Article.where(id: ids).includes(:notes).order(id: :desc).limit(3).to_a
    rows.map { |row| row.notes.map { |note| note.id }.sort }
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> Vec<Vec<i64>> {
    let rows = Article::r#where(std::collections::HashMap::from([("id", ids)])).includes("notes").order_by([("id", "desc")]).limit(3_i64).to_a();
    rows.clone().into_iter().map(|row| { let mut values = row.notes().into_iter().map(|note| note.id()).collect::<Vec<_>>(); values.sort(); values }).collect::<Vec<_>>()
}
```

The handwritten Rust provider does not support `includes` in this case.

## 59. Existence on an empty page

Rails **6.57 µs** | Shared Rust **5.30 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(ids)
    Article.where(id: ids).limit(0).exists?
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> bool {
    Article::r#where(std::collections::HashMap::from([("id", ids)])).limit(0_i64).exists_pred()
}
```

The handwritten Rust provider does not support `exists?` in this case.

This case short-circuited without issuing SQL.

## 60. First record after an offset

Rails **83.01 µs** | Shared Rust **13.29 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(ids)
    Article.where(id: ids).order(id: :desc).limit(3).offset(1).first
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> Option<Article> {
    Article::r#where(std::collections::HashMap::from([("id", ids)])).order_by([("id", "desc")]).limit(3_i64).offset(1_i64).first()
}
```

The handwritten Rust provider does not support `order_by` in this case.

## 61. Find one record by a quoted name

Rails **19.58 µs** | Shared Rust **8.40 µs** | Native Rust **2.53 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(label)
    Article.find_by(name: label)
  end
end
```

```rust
pub fn query_rows(&self, label: serde_json::Value) -> Option<Article> {
    Article::find_by(std::collections::HashMap::from([("name", label)]))
}
```

## 62. Filtered update with a quoted replacement

Rails **127.00 µs** | Shared Rust **20.74 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(ids)
    changed = Article.where(id: ids).update_all(name: "Editor's choice")
    [changed, Article.order(:id).pluck(:name)]
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> (i64, Vec<Option<String>>) {
    let changed = Article::r#where(std::collections::HashMap::from([("id", ids)])).update_all(std::collections::HashMap::from([("name", "Editor's choice")]));
    (changed, Article::order("id").pluck::<Option<String>>("name"))
}
```

The handwritten Rust provider does not support `update_all` in this case.

## 63. Filtered updates in uneven batches

Rails **381.23 µs** | Shared Rust **25.47 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    changed = Article.where(lol: true).in_batches(of: 3).update_all(score: 20)
    [changed, Article.where(score: 20).order(:id).pluck(:id)]
  end
end
```

```rust
pub fn query_rows(&self) -> (i64, Vec<i64>) {
    let changed = Article::r#where(std::collections::HashMap::from([("lol", true)])).in_batches(3_i64).update_all(std::collections::HashMap::from([("score", 20_i64)]));
    (changed, Article::r#where(std::collections::HashMap::from([("score", 20_i64)])).order("id").pluck::<i64>("id"))
}
```

The handwritten Rust provider does not support `in_batches` in this case.

## 64. Delete rows in bounded batches

Rails **357.33 µs** | Shared Rust **15.62 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    removed = Article.where(group_id: 2).in_batches(of: 2).delete_all
    [removed, Article.order(:id).pluck(:id)]
  end
end
```

```rust
pub fn query_rows(&self) -> (i64, Vec<i64>) {
    let removed = Article::r#where(std::collections::HashMap::from([("group_id", 2_i64)])).in_batches(2_i64).delete_all();
    (removed, Article::order("id").pluck::<i64>("id"))
}
```

The handwritten Rust provider does not support `in_batches` in this case.

## 65. Commit two dependent writes

Rails **194.90 µs** | Shared Rust **38.16 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.transaction do
      Article.where(group_id: 1).update_all(score: 42)
      Article.where(score: 42, id: 2).delete_all
    end
    Article.order(:id).pluck(:id, :score)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<(i64, Option<i64>)> {
    Article::transaction(|| {
        Article::r#where(std::collections::HashMap::from([("group_id", 1_i64)])).update_all(std::collections::HashMap::from([("score", 42_i64)]));
        Article::r#where(std::collections::HashMap::from([("score", serde_json::Value::from(42_i64)), ("id", serde_json::Value::from(2_i64))])).delete_all();
        Ok(())
    });
    Article::order("id").pluck::<(i64, Option<i64>)>(["id", "score"])
}
```

The handwritten Rust provider does not support `update_all` in this case.

## 66. Undo an update and a delete

Rails **217.70 µs** | Shared Rust **39.74 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.transaction do
      Article.where(group_id: 1).update_all(score: 42)
      Article.where(score: 42, id: 2).delete_all
      raise ActiveRecord::Rollback
    end
    Article.order(:id).pluck(:id, :score)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<(i64, Option<i64>)> {
    Article::transaction(|| {
        Article::r#where(std::collections::HashMap::from([("group_id", 1_i64)])).update_all(std::collections::HashMap::from([("score", 42_i64)]));
        Article::r#where(std::collections::HashMap::from([("score", serde_json::Value::from(42_i64)), ("id", serde_json::Value::from(2_i64))])).delete_all();
        Err(relation::Rollback)
    });
    Article::order("id").pluck::<(i64, Option<i64>)>(["id", "score"])
}
```

The handwritten Rust provider does not support `update_all` in this case.

## 67. Integer sum and optional extrema

Rails **115.02 µs** | Shared Rust **13.15 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(ids)
    rows = Article.where(id: ids)
    [rows.sum(:score), rows.minimum(:score), rows.maximum(:score)]
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> (i64, Option<i64>, Option<i64>) {
    let rows = Article::r#where(std::collections::HashMap::from([("id", ids)]));
    (rows.sum("score"), rows.minimum("score"), rows.maximum("score"))
}
```

The handwritten Rust provider does not support `sum` in this case.

## 68. Outer and nested filters share a statement

Rails **98.08 µs** | Shared Rust **30.25 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(flag)
    matching = Note.where(flagged: flag).select(:article_id)
    Article.where(group_id: 2).where(id: matching).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self, flag: serde_json::Value) -> Vec<i64> {
    let matching = Note::r#where(std::collections::HashMap::from([("flagged", flag)])).select("article_id");
    Article::r#where(std::collections::HashMap::from([("group_id", 2_i64)])).r#where(std::collections::HashMap::from([("id", matching.clone())])).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `select` in this case.

## 69. Distinct parent IDs across a join

Rails **85.05 µs** | Shared Rust **34.21 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    Article.joins(:notes).distinct.order(:id).limit(1).offset(1).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::joins("notes").distinct().order("id").limit(1_i64).offset(1_i64).pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 70. Nested inner join

Rails **100.63 µs** | Shared Rust **57.41 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    Article.joins(notes: :replies).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::joins_tree([("notes", "replies")]).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 71. Join a has_many through association

Rails **98.01 µs** | Shared Rust **52.49 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes
  has_many :replies, through: :notes

  def query_rows
    Article.joins(:replies).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::joins("replies").order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 72. Nested left joins

Rails **105.49 µs** | Shared Rust **64.84 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes

  def query_rows
    Article.left_joins(notes: :replies).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::left_joins_tree([("notes", "replies")]).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

## 73. Preload through an intermediate model

Rails **518.90 µs** | Shared Rust **160.48 µs**

```ruby
class Article < ApplicationRecord
  has_many :notes
  has_many :replies, through: :notes

  def query_rows
    rows = Article.preload(:replies).order(:id).to_a
    Reply.delete_all
    rows.map { |row| row.replies.map { |reply| reply.id }.sort }
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<Vec<i64>> {
    let rows = Article::preload("replies").order("id").to_a();
    Reply::delete_all();
    rows.clone().into_iter().map(|row| { let mut values = row.replies().into_iter().map(|reply| reply.id()).collect::<Vec<_>>(); values.sort(); values }).collect::<Vec<_>>()
}
```

The handwritten Rust provider does not support `preload` in this case.

## 74. Filter and sort an all relation

Rails **57.33 µs** | Shared Rust **15.21 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.all.where.not(id: 2).order(:group_id, :score).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::all_relation().where_not(std::collections::HashMap::from([("id", 2_i64)])).order_columns(["group_id", "score"]).pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `order_columns` in this case.

## 75. Filter an empty relation

Rails **15.66 µs** | Shared Rust **53.10 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(ids)
    rows = Article.none
    rows.where(id: ids).order(:id).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self, ids: serde_json::Value) -> Vec<i64> {
    let rows = Article::none();
    rows.r#where(std::collections::HashMap::from([("id", ids)])).order("id").pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `pluck` in this case.

This case short-circuited without issuing SQL.

## 76. Replace the sort order with two keys

Rails **60.02 µs** | Shared Rust **13.76 µs**

```ruby
class Article < ApplicationRecord
  def query_rows
    Article.order(id: :asc).reorder(score: :desc, id: :desc).limit(4).pluck(:id)
  end
end
```

```rust
pub fn query_rows(&self) -> Vec<i64> {
    Article::order_by([("id", "asc")]).reorder_by([("score", "desc"), ("id", "desc")]).limit(4_i64).pluck::<i64>("id")
}
```

The handwritten Rust provider does not support `reorder_by` in this case.

## 77. Column chosen at runtime

Rails **38.98 µs**

```ruby
class Article < ApplicationRecord
  def query_rows(column)
    Article.order(:id).pluck(column)
  end
end
```

The Rust prototype rejected dynamic pluck because the column determines the result type.

The handwritten Rust provider does not support `order` in this case.
