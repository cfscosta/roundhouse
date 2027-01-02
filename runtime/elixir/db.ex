# Roundhouse Elixir DB runtime.
#
# Hand-written helpers the Elixir emitter copies verbatim into each
# generated project as `lib/roundhouse/db.ex`. Owns the per-test
# SQLite connection and hides `exqlite`'s low-level NIF API from the
# generated save/destroy/count/find functions.
#
# Stored in the test process's dictionary (`Process.put/2`) — ExUnit
# runs each test in its own process, so no cross-test bleed. When
# `async: true` tests run concurrently, each gets its own connection
# naturally.

defmodule Roundhouse.Db do
  @moduledoc false

  @doc """
  Open a fresh `:memory:` SQLite database, run the schema DDL, and
  install the connection in the test process's dict. `schema_sql`
  may contain multiple statements separated by `;\\n` — we split and
  dispatch each non-empty chunk.
  """
  @spec setup_test_db(String.t()) :: :ok
  def setup_test_db(schema_sql) do
    if prev = Process.get(:roundhouse_conn) do
      Exqlite.Sqlite3.close(prev)
    end

    {:ok, conn} = Exqlite.Sqlite3.open(":memory:")

    schema_sql
    |> String.split(";\n")
    |> Enum.each(fn stmt ->
      stmt = String.trim(stmt)
      unless stmt == "" do
        :ok = Exqlite.Sqlite3.execute(conn, stmt)
      end
    end)

    Process.put(:roundhouse_conn, conn)
    :ok
  end

  defp connection do
    Process.get(:roundhouse_conn) || :persistent_term.get({__MODULE__, :conn}, nil) ||
      raise "db not initialized; call setup_test_db/1 or open_production_db/2 first"
  end

  @doc "Borrow a connection. In shared Relation servers, use with_connection/1."
  @spec conn() :: Exqlite.Sqlite3.db()
  def conn do
    case connection() do
      {:shared, _} -> raise "server database access requires with_connection/1"
      db -> db
    end
  end

  # Server requests share one SQLite handle. Reserve it for the complete
  # transaction, including reads, and for each standalone operation. Test
  # connections and calls inside an existing lease are already process-local.
  def with_connection(run) do
    case connection() do
      {:shared, owner} ->
        ticket = Process.monitor(owner)
        send(owner, {:checkout, self(), ticket})

        receive do
          {:granted, ^ticket, db} ->
            Process.put(:roundhouse_conn, db)
            try do
              run.(db)
            after
              Process.delete(:roundhouse_conn)
              send(owner, {:release, ticket})
              Process.demonitor(ticket, [:flush])
            end

          {:DOWN, ^ticket, :process, ^owner, reason} ->
            exit({:database_owner_down, reason})
        end

      db ->
        run.(db)
    end
  end

  # The mailbox is the FIFO. While leased, leave later checkouts in the
  # mailbox and wake immediately on release or death of the borrower.
  defp serve(db) do
    receive do
      {:checkout, pid, ticket} ->
        monitor = Process.monitor(pid)
        send(pid, {:granted, ticket, db})

        receive do
          {:release, ^ticket} -> Process.demonitor(monitor, [:flush])
          {:DOWN, ^monitor, :process, ^pid, _} -> :ok
        end

        # A killed request skips its catch/after clauses.
        if Exqlite.Sqlite3.transaction_status(db) == {:ok, :transaction} do
          :ok = Exqlite.Sqlite3.execute(db, "ROLLBACK")
        end

        serve(db)

      :close ->
        Exqlite.Sqlite3.close(db)
    end
  end

  @doc """
  Run a mutating statement (INSERT / UPDATE / DELETE). Returns the
  rowid of the last insert on the connection — useful for INSERTs;
  meaningless for the other operations (caller just ignores it).
  """
  @spec execute(String.t(), list()) :: integer()
  def execute(sql, params \\ []) do
    with_connection(fn conn ->
      {:ok, stmt} = Exqlite.Sqlite3.prepare(conn, sql)
      :ok = Exqlite.Sqlite3.bind(stmt, params)
      :done = Exqlite.Sqlite3.step(conn, stmt)
      id = unwrap_rowid(Exqlite.Sqlite3.last_insert_rowid(conn))
      :ok = Exqlite.Sqlite3.release(conn, stmt)
      id
    end)
  end

  @doc false
  @spec last_insert_rowid() :: integer()
  def last_insert_rowid do
    with_connection(fn db -> unwrap_rowid(Exqlite.Sqlite3.last_insert_rowid(db)) end)
  end

  # Older exqlite returned the bare integer; 0.36+ returns
  # `{:ok, rowid}`. Accept both shapes so the runtime doesn't pin a
  # version.
  defp unwrap_rowid({:ok, n}) when is_integer(n), do: n
  defp unwrap_rowid(n) when is_integer(n), do: n

  @doc "Run a single-row SELECT; returns the row list or nil."
  @spec query_one(String.t(), list()) :: list() | nil
  def query_one(sql, params \\ []) do
    with_connection(fn conn ->
      {:ok, stmt} = Exqlite.Sqlite3.prepare(conn, sql)
      :ok = Exqlite.Sqlite3.bind(stmt, params)

      result =
        case Exqlite.Sqlite3.step(conn, stmt) do
          {:row, row} -> row
          :done -> nil
        end

      :ok = Exqlite.Sqlite3.release(conn, stmt)
      result
    end)
  end

  @doc "Run a multi-row SELECT; returns a list of row lists."
  @spec query_all(String.t(), list()) :: [list()]
  def query_all(sql, params \\ []) do
    with_connection(fn conn ->
      {:ok, stmt} = Exqlite.Sqlite3.prepare(conn, sql)
      :ok = Exqlite.Sqlite3.bind(stmt, params)
      rows = drain(conn, stmt, [])
      :ok = Exqlite.Sqlite3.release(conn, stmt)
      rows
    end)
  end

  defp drain(conn, stmt, acc) do
    case Exqlite.Sqlite3.step(conn, stmt) do
      {:row, row} -> drain(conn, stmt, [row | acc])
      :done -> Enum.reverse(acc)
    end
  end

  @doc "Scalar query — first column of single row."
  @spec scalar(String.t(), list()) :: any()
  def scalar(sql, params \\ []) do
    [val] = query_one(sql, params)
    val
  end

  @doc """
  Open a file-backed SQLite connection, apply the schema DDL when
  the target DB has no tables yet, and publish the handle to request
  processes. Used by `Roundhouse.Server.start/2` at process boot; skips
  schema on a populated DB so a compare-staged seed isn't
  clobbered. Mirrors the rust/python/go/crystal open_production_db
  siblings.
  """
  @spec open_production_db(String.t(), String.t()) :: :ok
  def open_production_db(path, schema_sql) do
    if prev = Process.delete(:roundhouse_conn) do
      Exqlite.Sqlite3.close(prev)
    end

    File.mkdir_p!(Path.dirname(path))
    {:ok, conn} = Exqlite.Sqlite3.open(path)
    # As Rails' SQLite adapter opens its own (DEFAULT_PRAGMAS): SQLite's rollback
    # journal at FULL fsyncs the database and its journal on every commit; WAL at
    # NORMAL fsyncs only at a checkpoint, and loses at most the last commits to a
    # power failure, never to a process crash.
    :ok = Exqlite.Sqlite3.execute(conn, "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL")

    {:ok, stmt} =
      Exqlite.Sqlite3.prepare(
        conn,
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"
      )

    count =
      case Exqlite.Sqlite3.step(conn, stmt) do
        {:row, [n]} -> n
        _ -> 0
      end

    :ok = Exqlite.Sqlite3.release(conn, stmt)

    if count == 0 do
      schema_sql
      |> String.split(";\n")
      |> Enum.each(fn s ->
        s = String.trim(s)
        unless s == "" do
          :ok = Exqlite.Sqlite3.execute(conn, s)
        end
      end)
    end

    # Only projects linked to the shared Relation use its transaction protocol.
    handle =
      if Code.ensure_loaded?(Roundhouse.RelationHost),
        do: {:shared, spawn(fn -> serve(conn) end)},
        else: conn

    old = :persistent_term.get({__MODULE__, :conn}, nil)
    :persistent_term.put({__MODULE__, :conn}, handle)
    if match?({:shared, _}, old), do: send(elem(old, 1), :close)
    :ok
  end
end
