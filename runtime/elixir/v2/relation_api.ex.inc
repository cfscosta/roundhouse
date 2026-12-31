  # The RBS entry points call the compiled Ruby methods below.
  def where(rows, sql, args), do: elem(run_where(rows, sql, args), 1)
  def where(rows, values), do: elem(run_filter_hash(rows, H.columns(values), []), 1)
  def where_not(rows, values), do: elem(run_exclude_hash(rows, H.columns(values), []), 1)
  def where_subquery(rows, name, query), do: elem(run_filter_subquery(rows, %{name => query}, []), 1)
  def where_not_subquery(rows, name, query), do: elem(run_exclude_subquery(rows, %{name => query}, []), 1)
  def select(rows, name), do: elem(run_select_symbols(rows, [name]), 1)
  def group_column(rows, name), do: elem(run_group(rows, [name]), 1)
  def order_column(rows, name, dir), do: elem(run_order_sql(rows, elem(run_column_order(rows, name, dir),1)),1)
  def reorder_column(rows, name, dir), do: elem(run_reorder_sql(rows, elem(run_column_order(rows, name, dir),1)),1)
  def order_key(rows, dir), do: elem(run_order_sql(rows, elem(run_key_order(rows, dir),1)),1)
  def where_from(rows, name, start) do
    column = elem(run_qualified_column_sql(rows,name),1)
    where(rows, elem(run_bounds_sql(rows,column,to_string(start),nil,false),1), [])
  end
  def either(rows, other), do: elem(run_or(rows,other),1)
  def pluck(rows, names, types), do: H.pluck(rows,names,types)
  def ids(rows), do: H.ids(rows)
  def find_by(rows,values), do: take(where(rows,values))
