
  // The RBS entry points delegate to the linked Ruby methods above.
  build: (attrs: Conditions) => M;

  where(condition: string | Conditions, args: (number | string)[] = []) {
    return typeof condition === "string" ? this.where_sql(condition, args) : this.filter_hash(condition, []);
  }
  where_not(values: Conditions) { return this.exclude_hash(values, []); }
  where_subquery(name: string, query: Subquery) { return this.filter_subquery({ [name]: query }, []); }
  where_not_subquery(name: string, query: Subquery) { return this.exclude_subquery({ [name]: query }, []); }
  where_from(name: string, start: number) {
    return this.where(this.bounds_sql(this.qualified_column_sql(name), String(start), null, false));
  }
  find_by(values: Conditions) { return this.where(values).take(); }
  select(name: string) { return this.select_symbols([name]); }
  group_column(name: string) { return this.group([name]); }
  order_column(name: string, dir: string) { return this.order_sql(this.column_order(name, dir)); }
  reorder_column(name: string, dir: string) { return this.reorder_sql(this.column_order(name, dir)); }
  order_key(dir: string) { return this.order_sql(this.key_order(dir)); }
  ids(): number[] { return this.pluck(["id"], ["integer"]); }

  pluck(names: string[], types: string[]): any[] {
    if (this.is_null_relation()) return [];
    const sql = this.pluck_projection_sql(names.map(n => this.predicate_column_sql(n)));
    return read(sql, stmt => {
      const row = types.map((type, i) => {
        switch (type) {
          case "integer": return Db.column_int_opt(stmt, i);
          case "text": return Db.column_text_opt(stmt, i);
          case "boolean": return Db.column_bool_opt(stmt, i);
          case "float": return Db.column_float_opt(stmt, i);
          default: throw new Error("unknown projection type");
        }
      });
      return row.length === 1 ? row[0] : row;
    });
  }
