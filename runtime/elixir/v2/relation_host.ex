# Model modules implement the descriptor directly. Keep SQL construction
# in the compiled Ruby Relation and database access in the existing model.
defmodule Roundhouse.RelationHost do
  @moduledoc false

  def _table_sql(model), do: model._table_sql()
  def _columns_sql(model), do: model._columns_sql()
  def _hydrate_all(model, sql), do: model._hydrate_all(sql)
  def escape_value(value) when is_integer(value), do: Db.escape_int(value)
  def quote_column_name(name), do: "\"" <> String.replace(name, "\"", "\"\"") <> "\""
end
