# Execute the same generated applications and Rails oracle as Rust.
require_relative "app"

def driver(c, name)
  seed = JSON.generate(RelationMatrix.seed(c))
  args = JSON.generate(c.fetch("examples").map(&:first))
  <<~EX
    defmodule Matrix do
      def canonical(%{__struct__: type, id: id}), do: List.last(Module.split(type)) <> "#" <> to_string(id)
      def canonical(value) when is_list(value), do: Enum.map(value, &canonical/1)
      def canonical(value) when is_tuple(value), do: canonical(Tuple.to_list(value))
      def canonical(value), do: value
    end

    Roundhouse.Db.setup_test_db(Roundhouse.SchemaSQL.create_tables())
    for args <- Jason.decode!(~S|#{args}|) do
      Enum.each(Jason.decode!(~S|#{seed}|), &Db.exec/1)
      receiver = Article.find(1)
      {result, sql} = Db.capture_sql(fn -> apply(Article, :#{name}, [receiver | args]) end)
      IO.puts(Jason.encode!([Matrix.canonical(result), sql]))
    end
  EX
end

# Follow calls to named scopes, private helpers, and service objects.
def linked?(dir, name)
  return false unless File.file?(File.join(dir, "active_record_relation.ex"))
  article = File.read(File.join(dir, "article.ex"))
  pending = [name]
  seen = {}
  until pending.empty?
    method = pending.pop
    next if seen[method]
    seen[method] = true
    body = article[/^  def #{Regexp.escape(method)}\(.*?^  end/m]
    next unless body
    return true if body.match?(/ActiveRecord\.Relation\.|Roundhouse\.RelationModels\.related/)
    body.scan(/\b(Article\w+)\.new\b/).flatten.each do |service|
      path = File.join(dir, "#{service.downcase}.ex")
      return true if File.file?(path) && File.read(path).include?("ActiveRecord.Relation.")
    end
    pending.concat(body.scan(/\b(?:Article\.)?(\w+)\(/).flatten)
  end
  false
end


def probe(cli, root, c, mode, operations)
  write_app(File.join(root, "input"), c)
  flags = mode == "off" ? ["--query-optimization=off"] : []
  out, err, status = Open3.capture3(cli, "--target", "elixir", "--with-ar-shared-runtime",
                                    *flags, "input", "-o", "app", chdir: root)
  errors = err.lines.grep(/error\[/)
  unless status.success?
    raise "unexpected CLI failure: #{out}#{err}" unless status.exitstatus == 1 && !errors.empty?
    if c.fetch("key") == "pluck-dynamic" && errors.one? &&
       errors.first.include?("error[unsupported]: dynamic_pluck not supported (elixir):")
      return ["expected_diagnostic", errors.first.strip]
    end
    return ["rejected", errors.map(&:strip)]
  end
  return ["unexpected_diagnostics", errors] unless errors.empty?

  project = File.join(root, "app")
  src = File.join(project, "lib")
  name = c.fetch("name")
  return ["ordinary", name] unless linked?(src, name)
  if c.fetch("key") == "local-service-chain"
    # Both calls build the same lazy filter, so SQL observation alone
    # cannot catch duplicate evaluation during instance dispatch.
    model = File.read(File.join(src, "article.ex"))
    return ["duplicate_receiver", name] unless model.scan(/\.keep_enabled\(/).size == 1
  end

  File.write(File.join(project, "matrix.exs"), driver(c, name))
  if (lib = ENV["ELIXIR_MATRIX_LIB"])
    paths = Dir[File.join(File.realpath(lib), "*/ebin")].reject { |p| p.end_with?("/app/ebin") }
    deps = paths.flat_map { |path| ["-pa", path] }
    builds = [["elixirc", *deps, "-o", "beams", "lib"]]
    run = ["elixir", *deps, "-pa", "beams", "matrix.exs"]
  else
    builds = [["mix", "deps.get"], ["mix", "compile"]]
    run = ["mix", "run", "--no-compile", "matrix.exs"]
  end
  builds.each do |build|
    log, status = Open3.capture2e(*build, chdir: project)
    return ["build_failed", log] unless status.success?
  end
  out, err, status = Open3.capture3(*run, chdir: project)
  return ["execution_failed", err] unless status.success?

  actual = out.lines.map do |line|
    value, sql = JSON.parse(line)
    [value, sql.map { |statement| statement.split.first.upcase }]
  end
  expected = c.fetch("examples").map(&:last).zip(operations)
  return ["mismatch", { expected: expected, actual: actual }] unless actual.eql?(expected)
  ["shared", actual]
end

abort "usage: ruby elixir.rb PATH_TO_ROUNDHOUSE" unless ARGV.size == 1
cli = File.realpath(ARGV.first)
reference, status = Open3.capture2(RbConfig.ruby, File.join(__dir__, "oracle.rb"), "--extended", "--operations")
exit(status.exitstatus || 1) unless status.success?
operations = JSON.parse(reference)
jobs = Integer(ENV.fetch("ELIXIR_MATRIX_JOBS", "1"))
abort "ELIXIR_MATRIX_JOBS must be positive" unless jobs.positive?
results = {}
Dir.mktmpdir("relation-matrix") do |dir|
  RelationMatrix.extended_cases.each_slice(jobs) do |cases|
    workers = cases.map do |c|
      Thread.new do
        key = c.fetch("key")
        modes = %w[off on].to_h do |mode|
          Dir.mktmpdir("app", dir) do |root|
            state, details = probe(cli, root, c, mode, operations.fetch(key))
            warn "#{key} #{mode}: #{state}"
            warn details.to_s.lines.last(12).join unless %w[shared expected_diagnostic].include?(state)
            [mode, { status: state, details: details }]
          end
        end
        [key, modes]
      end
    end
    results.merge!(workers.map(&:value).to_h)
  end
end

puts JSON.pretty_generate(results)
complete = results.all? do |key, modes|
  expected = key == "pluck-dynamic" ? "expected_diagnostic" : "shared"
  modes.values.all? { |result| result[:status] == expected }
end
exit 1 unless complete
