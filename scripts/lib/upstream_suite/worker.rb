# frozen_string_literal: true

# Boot the emitted tree once, then run each upstream test file in a fork of
# it, so files cannot see each other and the boot is paid for once.
# scripts/upstream-suite is the front end and sends the job on stdin.

require "json"
job = JSON.parse($stdin.read)
stage = File.realpath(job["stage"])
replaced = job["replaces"]

require "minitest"
require File.join(job["tree"], "boot")
Minitest.seed = 0

# The gem under test is installed on most machines, so an unblocked require would test it against itself.
module UpstreamSuiteRequires
  class << self
    attr_accessor :replaced, :stage
    def replaced?(path) = replaced.any? { |name| path == name || path.start_with?("#{name}/") }
    def staged?(path) = $LOAD_PATH.any? { |d| d.start_with?(stage) && File.exist?(File.join(d, "#{path}.rb")) }
  end

  def require(path)
    name = path.to_s
    return false if UpstreamSuiteRequires.replaced?(name) && !UpstreamSuiteRequires.staged?(name)
    super
  end
  private :require
end
UpstreamSuiteRequires.replaced = replaced
UpstreamSuiteRequires.stage = stage
Object.prepend(UpstreamSuiteRequires)

if job["all_failures"]
  # A test stops at its first failed assertion, which hides every later difference in the same test.
  module UpstreamSuiteSoftAssert
    def assert(test, message = nil)
      super
    rescue Minitest::Assertion => e
      failures << e
      true
    end
  end
  Minitest::Test.prepend(UpstreamSuiteSoftAssert)
end

def upstream_suite_results
  Minitest::Runnable.runnables.each_with_object({}) do |klass, results|
    klass.runnable_methods.each do |name|
      run = klass.new(name).run
      messages = run.failures.map do |f|
        next "#{f.location}: #{f.message}" unless f.is_a?(Minitest::UnexpectedError)
        "#{f.error.class}: #{f.error.message}\n#{f.error.backtrace.first(4).join("\n")}"
      end
      results["#{klass}##{name}"] = { "status" => run.failures.empty? ? "pass" : "fail", "messages" => messages }
    end
  end
end

def upstream_suite_run(stage, file, replaced, result)
  path = File.join(stage, file)
  folders = File.dirname(file).split("/")
  roots = folders.each_index.select { |i| %w[test spec].include?(folders[i]) }.map { |i| File.join(stage, *folders[0..i]) }
  $LOAD_PATH.unshift(File.dirname(path), *roots.reverse)
  load path
  results = upstream_suite_results
  # Not one spelling: Rails' gems drop the underscore of their require path, and view_component keeps it.
  gems = replaced.flat_map { |n| [n, n.delete("_"), n.tr("/", "-")] }.uniq.map { |n| Regexp.escape(n) }.join("|")
  leaked = $LOADED_FEATURES.grep(%r{/gems/(#{gems})-\d+(\.\w+)*(-[^/]+)?/})
  abort "the real gem was loaded:\n#{leaked.first(5).join("\n")}" unless leaked.empty?
  File.write("#{result}.tmp", JSON.generate(results))
  File.rename("#{result}.tmp", result)
end

running = {}
queue = job["files"].each_with_index.to_a
until queue.empty? && running.empty?
  while running.size < job["jobs"] && (file, index = queue.shift)
    slot = File.join(job["out"], index.to_s)
    pid = fork do
      $stdout.reopen("#{slot}.log", "w")
      $stderr.reopen($stdout)
      upstream_suite_run(stage, file, replaced, "#{slot}.json")
      $stdout.flush
      exit!(0)
    end
    running[pid] = [slot, Process.clock_gettime(Process::CLOCK_MONOTONIC) + job["timeout"]]
  end
  running.delete_if do |pid, (slot, deadline)|
    next true if Process.waitpid(pid, Process::WNOHANG)
    next false if Process.clock_gettime(Process::CLOCK_MONOTONIC) < deadline
    Process.kill(:KILL, pid)
    Process.waitpid(pid)
    File.write("#{slot}.log", "timed out after #{job["timeout"]}s\n")
    true
  end
  sleep 0.01
end
