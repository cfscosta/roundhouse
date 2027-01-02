# Execute the same generated applications and Rails oracle as Rust.
require_relative "app"

def driver(c, name)
  seed = JSON.generate(RelationMatrix.seed(c))
  args = JSON.generate(c.fetch("examples").map(&:first))
  <<~TS
    import { Article } from "./app/models/article.js";
    import { Db } from "./src/db.js";
    import { Schema } from "./src/schema.js";
    import { Relation } from "./src/relation.js";

    function canonical(value: any): any {
      if (Array.isArray(value)) return value.map(canonical);
      if (value && typeof value === "object" && "id" in value) return value.constructor.name + "#" + value.id;
      if (value === undefined) throw new Error("expected null, got undefined");
      return value;
    }

    Db.configure(":memory:");
    Schema.statements().forEach(Db.exec);
    const {exec, prepare} = Db;
    const init = Relation.prototype._start_lists;
    let linked = false;
    Relation.prototype._start_lists = function() { linked = true; return init.call(this); };
    for (const args of #{args}) {
      #{seed}.forEach(exec);
      const receiver = Article._adapter_find_by_id(1);
      linked = false;
      const sql: string[] = [];
      Db.exec = s => { if (!["BEGIN","COMMIT","ROLLBACK"].includes(s)) sql.push(s); return exec(s); };
      Db.prepare = s => { sql.push(s); return prepare(s); };
      const result = receiver.#{name}(...args);
      if (!linked) throw new Error("method never constructed a shared relation");
      console.log(JSON.stringify([canonical(result), sql]));
      Db.exec = exec;
      Db.prepare = prepare;
    }
    Db.close();
  TS
end

def probe(cli, root, c, mode, operations)
  write_app(File.join(root, "input"), c)
  flags = mode == "off" ? ["--query-optimization=off"] : []
  out, err, status = Open3.capture3(cli, "--target", "typescript", "--with-ar-shared-runtime",
                                    *flags, "input", "-o", "app", chdir: root)
  errors = err.lines.grep(/error\[/)
  unless status.success?
    raise "unexpected CLI failure: #{out}#{err}" unless status.exitstatus == 1 && !errors.empty?
    if c.fetch("key") == "pluck-dynamic" && errors.one? &&
       errors.first.include?("error[unsupported]: dynamic_pluck not supported (typescript):")
      return ["expected_diagnostic", errors.first.strip]
    end
    return ["rejected", errors.map(&:strip)]
  end
  return ["unexpected_diagnostics", errors] unless errors.empty?

  project = File.join(root, "app")
  return ["ordinary", c.fetch("name")] unless File.file?(File.join(project, "src/relation.ts"))
  if (lib = ENV["ROUNDHOUSE_TYPESCRIPT_NODE_MODULES"])
    File.symlink(File.realpath(lib), File.join(project, "node_modules"))
  else
    log, status = Open3.capture2e("npm", "install", "--no-audit", "--no-fund", chdir: project)
    return ["install_failed", log] unless status.success?
  end
  log, status = Open3.capture2e("node", "node_modules/typescript/bin/tsc", "--noEmit", chdir: project)
  return ["build_failed", log] unless status.success?
  File.write(File.join(project, "matrix.ts"), driver(c, c.fetch("name")))
  out, err, status = Open3.capture3("node", "--import", "tsx", "matrix.ts", chdir: project)
  return ["execution_failed", err] unless status.success?

  actual = out.lines.map do |line|
    value, sql = JSON.parse(line)
    [value, sql.map { |statement| statement.split.first.upcase }]
  end
  expected = c.fetch("examples").map(&:last).zip(operations)
  return ["mismatch", { expected: expected, actual: actual }] unless actual.eql?(expected)
  ["shared", actual]
end

abort "usage: ruby typescript.rb PATH_TO_ROUNDHOUSE" unless ARGV.size == 1
cli = File.realpath(ARGV.first)
reference, status = Open3.capture2(RbConfig.ruby, File.join(__dir__, "oracle.rb"), "--extended", "--operations")
exit(status.exitstatus || 1) unless status.success?
operations = JSON.parse(reference)
jobs = Integer(ENV.fetch("TYPESCRIPT_MATRIX_JOBS", "1"))
abort "TYPESCRIPT_MATRIX_JOBS must be positive" unless jobs.positive?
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
