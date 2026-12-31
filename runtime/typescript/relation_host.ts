// Host primitives for the shared Ruby Relation. Generated models already
// implement this descriptor using the schema projection and SQLite hydrator.
import { Db } from "./db.js";

interface ModelDescriptor<M> {
  _table_sql(): string;
  _columns_sql(): string;
  _hydrate_all(sql: string): M[];
}

const ActiveRecord = {
  adapter: {
    quote_column_name: (name: string) => '"' + name.replaceAll('"', '""') + '"',
    escape_value: Db.escape_int,
  },
};

const RelationHost = {
  clone<T extends object>(value: T): T {
    return Object.assign(Object.create(Object.getPrototypeOf(value)), value);
  },
};
