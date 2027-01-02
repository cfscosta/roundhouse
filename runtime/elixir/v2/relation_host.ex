# Primitives called from the compiled Ruby library. Models are descriptors.
defmodule Roundhouse.RelationHost do
  @moduledoc false
  alias ActiveRecord.Relation, as: R
  alias Roundhouse.RelationModels, as: Models

  def loop(state, test, body) do
    if test.(state), do: loop(body.(state), test, body), else: state
  end

  # Lists inside a boolean input are not charlists. The Ruby cast
  # compares their string form against a fixed set of scalar tokens.
  def string(value) when is_list(value) or is_map(value), do: inspect(value, charlists: :as_lists)
  def string(value), do: to_string(value)
  def add(a, b) when is_binary(a), do: a <> b
  def add(a, b), do: a + b
  def size(s) when is_binary(s), do: String.length(s)
  def size(xs), do: length(xs)
  def contains(s, x) when is_binary(s), do: String.contains?(s, x)
  def contains(xs, x), do: x in xs
  def at(s, i) when is_binary(s), do: String.at(s, i)
  def at(xs, i) when is_list(xs), do: Enum.at(xs, i)
  def at(map, key), do: Map.get(map, key)
  def integer(n) when is_integer(n), do: n
  def integer(s), do: String.to_integer(s)

  def _table_sql(model), do: model._table_sql()
  def _columns_sql(model), do: model._columns_sql()
  def _hydrate_all(model, sql), do: model._hydrate_all(sql)
  def table_name(model), do: model.table_name()
  def primary_key(_), do: "id"
  def schema_columns(model), do: Enum.map(model.schema_columns(), &to_string/1)
  def _join_tail(model, path), do: Models.path(model, path) |> Roundhouse.AssociationPath.render()
  def _lock_column(_), do: ""
  def _lock_bump_sql(_), do: raise("locking not supported")

  def _written_sql(model, name, value) do
    true = name in schema_columns(model)
    if is_nil(value), do: "NULL", else: escape_value(value)
  end

  def decode_plucked(_, _, value), do: value

  def build(rows, attrs) do
    rows.build.(Map.new(attrs, fn {name, value} -> {String.to_existing_atom(name), value} end))
  end

  def columns(values), do: Map.new(values, fn {name, value} -> {to_string(name), value} end)

  def persist(model, row) do
    {saved, _valid} = model.save(row)
    saved
  end

  def escape_value(:sql_null), do: "NULL"
  def escape_value(value) when is_integer(value), do: Db.escape_int(value)
  def escape_value(value) when is_boolean(value), do: Db.escape_bool_opt(value)
  def escape_value(value) when is_binary(value), do: Db.escape_string(value)
  def escape_value(value) when is_float(value), do: Db.escape_float_opt(value)
  def quote_column_name(name), do: "\"" <> String.replace(name, "\"", "\"\"") <> "\""
  def execute_ddl(sql), do: Db.exec(sql)
  def changes(), do: Db.changes()
  def select_rows(sql), do: read(sql, fn stmt -> %{"n" => to_string(Db.column_int(stmt, 0))} end)

  def select_integer_rows(sql),
    do: read(sql, fn stmt -> %{"value" => Db.column_int_opt(stmt, 0)} end)

  defp read(sql, row) do
    stmt = Db.prepare(sql)

    try do
      Stream.repeatedly(fn -> Db.step?(stmt) end)
      |> Stream.take_while(& &1)
      |> Enum.map(fn _ -> row.(stmt) end)
    after
      Db.finalize(stmt)
    end
  end

  def ids(rows), do: pluck(rows, ["id"], ["integer"])

  def pluck(rows, names, types) do
    if elem(R.run_null_relation?(rows), 1) do
      []
    else
      columns = Enum.map(names, &elem(R.run_predicate_column_sql(rows, &1), 1))
      sql = elem(R.run_pluck_projection_sql(rows, columns), 1)

      read(sql, fn stmt ->
        fields =
          Enum.with_index(types, fn
            "integer", i -> Db.column_int_opt(stmt, i)
            "text", i -> Db.column_text_opt(stmt, i)
            "boolean", i -> Db.column_bool_opt(stmt, i)
            "float", i -> Db.column_float_opt(stmt, i)
          end)

        case fields do
          [one] -> one
          many -> many
        end
      end)
    end
  end

  def transaction(block) do
    Roundhouse.Db.with_connection(fn _ -> run_transaction(block) end)
  end

  defp run_transaction(block) do
    Db.exec("BEGIN")

    try do
      case block.() do
        :commit -> Db.exec("COMMIT")
        :rollback -> Db.exec("ROLLBACK")
      end
    catch
      kind, reason ->
        Db.exec("ROLLBACK")
        :erlang.raise(kind, reason, __STACKTRACE__)
    end
  end

  def preload_associations(model, rows, names) do
    Enum.reduce(names, rows, fn name, owners ->
      {install, edges} = Models.edges(model, name)
      groups =
        Enum.reduce(edges, Enum.map(owners, &[&1]), fn {target, fk}, parents ->
          ids = parents |> List.flatten() |> Enum.map(& &1.id) |> Enum.uniq()

          grouped =
            if ids == [] do
              %{}
            else
              child = elem(R.run_filter_hash(R.new(target), %{Atom.to_string(fk) => ids}, []), 1)
              elem(R.to_a(child), 1) |> Enum.group_by(&Map.fetch!(&1, fk))
            end

          Enum.map(parents, fn group -> Enum.flat_map(group, &Map.get(grouped, &1.id, [])) end)
        end)

      Enum.zip_with(owners, groups, install)
    end)
  end
end

defmodule Roundhouse.QueryInput do
  @moduledoc false
  # Keep the VM's shortest digits, but use Ruby's decimal and exponent
  # conventions. The VM also prints some ordinary numbers (1.0e7) with e.
  def text(value) when is_float(value) and value == 0.0, do: Float.to_string(value)
  def text(value) when is_float(value) and value < 0, do: "-" <> text(-value)
  def text(value) when is_float(value) do
    {mantissa, power} =
      case String.split(Float.to_string(value), "e") do
        [plain] -> {plain, 0}
        [digits, exp] -> {digits, String.to_integer(exp)}
      end

    [whole, fraction] = String.split(mantissa, ".")
    raw = whole <> fraction
    significant = String.trim_leading(raw, "0")
    point = power + byte_size(significant) - byte_size(fraction)
    digits = String.trim_trailing(significant, "0")

    if point < -3 or (point > 15 and point >= byte_size(digits)) do
      sign = if point < 1, do: "-", else: "+"
      fixed(digits, 1) <> "e" <> sign <> String.pad_leading(Integer.to_string(abs(point - 1)), 2, "0")
    else
      fixed(digits, point)
    end
  end

  def text(value) when not is_map(value) and not is_list(value), do: to_string(value)
  def text(_), do: raise(ArgumentError, "expected scalar text")

  defp fixed(digits, point) when point <= 0, do: "0." <> String.duplicate("0", -point) <> digits
  defp fixed(digits, point) when point >= byte_size(digits), do: String.pad_trailing(digits, point, "0") <> ".0"
  defp fixed(digits, point) do
    {whole, fraction} = String.split_at(digits, point)
    whole <> "." <> fraction
  end

  def integer_key(value), do: cast(value, :key)
  def integer_bind(value), do: cast(value, :bind)
  def integer(value), do: predicate(value, &cast(&1, :predicate))

  def boolean(value),
    do:
      predicate(value, fn x ->
        case Roundhouse.ActiveSupport.cast_boolean(x) do
          nil -> :sql_null
          result -> result
        end
      end)

  defp predicate(nil, _), do: nil

  defp predicate(items, cast) when is_list(items) do
    values = Enum.reject(items, &is_nil/1)

    result =
      case values do
        [one] when is_list(one) ->
          predicate(one, cast)

        _ ->
          converted = Enum.map(values, cast)
          kept = Enum.reject(converted, &(&1 == :sql_null or is_list(&1)))

          if kept == [] and (:sql_null in converted or length(values) > 1),
            do: [:sql_null],
            else: kept
      end

    if nil in items, do: result ++ [nil], else: result
  end

  defp predicate(value, cast), do: cast.(value)

  defp cast(true, :predicate), do: 1
  defp cast(false, :predicate), do: 0
  defp cast(n, mode) when is_float(n), do: cast(trunc(n), mode)

  defp cast(n, _)
       when is_integer(n) and n >= -9_223_372_036_854_775_808 and n <= 9_223_372_036_854_775_807,
       do: n

  defp cast(n, :bind) when is_integer(n), do: max(-1.7976931348623157e308, min(n, 1.7976931348623157e308)) * 1.0
  defp cast(n, _) when is_integer(n), do: []

  defp cast(s, mode) when is_binary(s) do
    case Regex.run(~r/^[\x09-\x0D ]*([+-]?[0-9](?:_?[0-9])*+)/, s) do
      [_, n] -> cast(String.to_integer(String.replace(n, "_", "")), mode)
      nil -> cast(nil, mode)
    end
  end

  defp cast(_, :predicate), do: :sql_null
  defp cast(nil, _), do: 0
  defp cast(_, _), do: raise(ArgumentError, "expected a value supporting to_i")
end
