# Compare the generated Kotlin applications against the same Rails oracle as Rust.
require_relative "app"

def literal(value)
  case value
  when Array then "mutableListOf<Any?>(#{value.map { |v| literal(v) }.join(', ')})"
  when Hash
    raise "unexpected object" unless value.empty?
    "mutableMapOf<String, Any?>()"
  when Integer then "#{value}L"
  when String then JSON.generate(value).gsub('$') { '\$' }
  else JSON.generate(value)
  end
end

def driver(c, name)
  calls = c.fetch("examples").map do |args, _|
    <<~KT
      run {
          #{RelationMatrix.seed(c).map { |sql| "Db.exec(#{literal(sql)})" }.join("\n        ")}
          val receiver = Article.find(1L)
          val (result, sql) = Db.captureSql { receiver.#{name}(#{args.map { |v| literal(v) }.join(", ")}) }
          println(JSONArray(listOf(canonical(result), sql)))
      }
    KT
  end
  <<~KT
    package roundhouse

    import org.json.JSONArray
    import java.io.File

    private fun canonical(value: Any?): Any? = when (value) {
        is ActiveRecordBase -> value.javaClass.simpleName + "#" + value.id
        is List<*> -> value.map(::canonical)
        is Pair<*, *> -> canonical(value.toList())
        is Triple<*, *, *> -> canonical(value.toList())
        else -> value
    }

    fun main() {
        Db.setupTestDb(File("db/seed.sql").readText())
        #{calls.join}
    }
  KT
end

# Follow calls into model helpers and service constructors. A copy of the
# library elsewhere in the directory is not evidence that the method uses it.
def linked?(dir, name)
  links = File.join(dir, "RelationModels.kt")
  return false unless File.file?(File.join(dir, "shared/Relation.kt")) && File.file?(links)
  return false unless File.read(links).include?("fun Article.Companion._sharedRelation()")

  models = File.join(dir, "app/models")
  article = File.read(File.join(models, "Article.kt"))
  pending = [name]
  seen = {}
  until pending.empty?
    method = pending.pop
    next if seen[method]
    seen[method] = true
    body = article[/^( +)(?:open )?fun #{Regexp.escape(method)}\(.*?\n\1}/m]
    next unless body
    body.scan(/\b(Article\w+)\(/).flatten.each do |service|
      body += File.read(File.join(models, "#{service}.kt"))[/init \{.*?\n    }/m].to_s
    end
    return true if body.match?(/Article\.(?:where\w*|orderColumn|groupColumn|_sharedRelation|none|joins|leftJoins|leftOuterJoins|includes|preload)\(/)
    return true if body.include?(".notesRelation(") && body.include?(".firstOrCreate(")
    pending.concat(body.scan(/(?:Article|this)\.(\w+)\(/).flatten)
  end
  false
end

def probe(cli, root, c, mode, operations)
  write_app(File.join(root, "input"), c)
  flags = mode == "off" ? ["--query-optimization=off"] : []
  out, err, status = Open3.capture3(cli, "--target", "kotlin", "--with-ar-shared-runtime",
                                    *flags, "input", "-o", "app", chdir: root)
  errors = err.lines.grep(/error\[/)
  unless status.success?
    raise "unexpected CLI failure: #{out}#{err}" unless status.exitstatus == 1 && !errors.empty?
    if c.fetch("key") == "pluck-dynamic" && errors.one? &&
       errors.first.include?("error[unsupported]: dynamic_pluck not supported (kotlin):")
      return ["expected_diagnostic", errors.first.strip]
    end
    return ["rejected", errors.map(&:strip)]
  end
  return ["unexpected_diagnostics", errors] unless errors.empty?

  project = File.join(root, "app")
  src = File.join(project, "src/main/kotlin")
  name = c.fetch("name").gsub(/_(.)/) { Regexp.last_match(1).upcase }
  return ["ordinary", name] unless linked?(src, name)

  File.write(File.join(src, "Matrix.kt"), driver(c, name))
  if (classpath = ENV["KOTLIN_MATRIX_CLASSPATH"])
    build = ["kotlinc", "-jvm-target", "17", "-cp", classpath, src, "-d", File.join(project, "classes")]
    runtime = "classes#{File::PATH_SEPARATOR}#{classpath}"
  else
    build = ["gradle", "installDist", "--console=plain", "-q"]
    runtime = "build/install/roundhouse-app/lib/*"
  end
  log, status = Open3.capture2e(*build, chdir: project)
  return ["build_failed", log] unless status.success?
  out, err, status = Open3.capture3("java", "-cp", runtime, "roundhouse.MatrixKt", chdir: project)
  return ["execution_failed", err] unless status.success?
  actual = out.lines.map do |line|
    value, sql = JSON.parse(line)
    [value, sql.map { |statement| statement.split.first.upcase }]
  end
  expected = c.fetch("examples").map(&:last).zip(operations)
  return ["mismatch", { expected: expected, actual: actual }] unless actual.eql?(expected)
  ["shared", actual]
end

abort "usage: ruby kotlin.rb PATH_TO_ROUNDHOUSE" unless ARGV.size == 1
cli = File.realpath(ARGV.first)
reference, status = Open3.capture2(RbConfig.ruby, File.join(__dir__, "oracle.rb"), "--extended", "--operations")
exit(status.exitstatus || 1) unless status.success?
operations = JSON.parse(reference)
results = {}
Dir.mktmpdir("relation-matrix") do |dir|
  RelationMatrix.extended_cases.each do |c|
    key = c.fetch("key")
    results[key] = %w[off on].to_h do |mode|
      Dir.mktmpdir("app", dir) do |root|
        state, details = probe(cli, root, c, mode, operations.fetch(key))
        warn "#{key} #{mode}: #{state}"
        warn details unless %w[shared expected_diagnostic].include?(state)
        [mode, { status: state, details: details }]
      end
    end
  end
end
puts JSON.pretty_generate(results)
complete = results.all? do |key, modes|
  expected = key == "pluck-dynamic" ? "expected_diagnostic" : "shared"
  modes.values.all? { |result| result[:status] == expected }
end
exit 1 unless complete
