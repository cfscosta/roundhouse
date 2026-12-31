// Synchronous Node primitives used by the compiled Ruby classes below.
import { Db } from "./db.js";

interface ModelDescriptor<M> {
  table_name(): string;
  schema_columns(): string[];
  _table_sql(): string;
  _columns_sql(): string;
  _hydrate_all(sql: string): M[];
}
interface Subquery { to_subquery_sql(): string }
type Scalar = number | string | boolean | null;
type Conditions = Record<string, Scalar | Scalar[]>;
const sqlNull = Symbol("uncastable");

function read<T>(sql: string, decode: (stmt: number) => T): T[] {
  const stmt = Db.prepare(sql);
  const rows: T[] = [];
  try {
    while (Db.is_step(stmt)) rows.push(decode(stmt));
  } finally {
    Db.finalize(stmt);
  }
  return rows;
}

function escape(value: unknown): string {
  if (value == null || value === sqlNull) return "NULL";
  if (typeof value === "boolean") return Db.escape_bool(value);
  if (typeof value === "string") return Db.escape_string(value);
  if (typeof value === "bigint") return value.toString();
  if (typeof value === "number" && Number.isFinite(value)) return Db.escape_float_opt(value);
  throw new TypeError("expected a scalar query value");
}

const loaded = new WeakMap<object, Map<string, any[]>>();
const RelationHost = {
  quote_column_name: (name: string) => '"' + name.replaceAll('"', '""') + '"',
  escape_value: escape,
  execute_ddl(sql: string) { Db.exec(sql); },
  changes() { return Db.changes(); },
  select_rows: (sql: string) => read(sql, s => ({n: String(Db.column_int(s, 0))})),
  select_integer_rows: (sql: string) => read(sql, s => ({value: Db.column_int_opt(s, 0)})),
  decode_plucked: (_model, _key, value) => value,
  inspect: JSON.stringify,
  empty: value => Object.keys(value).length === 0,
  clone<T extends object>(value: T): T {
    return Object.assign(Object.create(Object.getPrototypeOf(value)), value);
  },
  _join_tail(model: ModelDescriptor<unknown>, name: string) {
    return AssociationPath.render(path(model.table_name(), name));
  },
  _written_sql(model: ModelDescriptor<unknown>, key: string, value: Scalar) {
    if (!model.schema_columns().includes(key)) throw new Error("unknown column");
    return escape(value);
  },
  unsupportedLock(): never { throw new Error("locking not supported"); },
  build<M>(rows: Relation<M>, attrs: Conditions) { return rows.build(attrs); },
  persist(_model, row) {
    if (!row.save()) throw new Error("could not save associated record");
    return row;
  },
  preload_associations(model: ModelDescriptor<any>, rows: any[], names: string[]) {
    for (const name of names) {
      let groups = rows.map(row => [row]);
      for (const [target, key] of edges(model.table_name(), name)) {
        const ids = [...new Set(groups.flat().map(row => row.id))];
        const byOwner = new Map<number, any[]>();
        if (ids.length) {
          for (const child of new Relation(target).where({ [key]: ids }).to_a()) {
            const id = child[key];
            if (!byOwner.has(id)) byOwner.set(id, []);
            byOwner.get(id).push(child);
          }
        }
        groups = groups.map(group => group.flatMap(row => byOwner.get(row.id) ?? []));
      }
      rows.forEach((row, i) => {
        if (!loaded.has(row)) loaded.set(row, new Map());
        loaded.get(row).set(name, groups[i]);
      });
    }
    return rows;
  },
};

function integer(value: unknown, mode: "predicate" | "key" | "bind"): any {
  if (typeof value === "boolean") return Number(value);
  if (typeof value === "number" && Number.isFinite(value)) value = BigInt(Math.trunc(value));
  if (typeof value === "string") {
    const prefix = /^[\t-\r ]*([+-]?\d(?:_?\d)*)/.exec(value);
    if (prefix) value = BigInt(prefix[1].replaceAll("_", ""));
  }
  if (typeof value !== "bigint") return mode === "predicate" ? sqlNull : 0;
  if (value >= -(1n << 63n) && value < (1n << 63n)) return value;
  return mode === "bind" ? (value < 0n ? -1e308 : 1e308) : [];
}

function predicate(value: unknown, convert: (v: unknown) => any): any {
  if (value == null) return null;
  if (!Array.isArray(value)) return convert(value);
  const items = value.filter(x => x != null);
  let kept;
  if (items.length === 1 && Array.isArray(items[0])) {
    kept = predicate(items[0], convert);
  } else {
    const converted = items.map(convert);
    kept = converted.filter(x => x !== sqlNull && !Array.isArray(x));
    if (!kept.length && (items.length > 1 || converted.includes(sqlNull))) kept = [sqlNull];
  }
  return items.length < value.length ? [...kept, null] : kept;
}

export const $RhRelationHost = {
  integer: value => predicate(value, x => integer(x, "predicate")),
  integer_key: value => integer(value, "key"),
  integer_bind: value => integer(value, "bind"),
  boolean: value => predicate(value, x => ActiveSupport.cast_boolean(Array.isArray(x) ? JSON.stringify(x) : x) ?? sqlNull),
  is_present: value => QueryParameter.is_present(value),
  text(value: unknown) {
    if (value != null && typeof value === "object") throw new TypeError("expected scalar text");
    return String(value ?? "");
  },
  transaction(block: () => string) {
    Db.exec("BEGIN");
    try {
      Db.exec(block() === "commit" ? "COMMIT" : "ROLLBACK");
    } catch (error) {
      Db.exec("ROLLBACK");
      throw error;
    }
  },
  related,
  loaded(row: object, key: string) {
    const group = loaded.get(row)?.get(key);
    if (!group) throw new Error("association is not loaded");
    return group;
  },
};
