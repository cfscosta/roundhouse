//! WebMock's own API in a test body, past what `lower::webmock` reads: bare `stub_request`, and RSpec's counts of requests.
//! `tests/webmock_forms.rb` says what each form answers; `spinel_net_http_start` runs it over Spinel's own WebMock.

use super::emit_and_run::{Overlay, real_blog};
use roundhouse::project::BuildTarget;

const FETCHER: &str = "require \"net/http\"\n\nclass Fetcher\n  def self.get(url)\n    Net::HTTP.get_response(URI.parse(url)).body\n  end\nend\n";

fn app() -> Overlay {
    real_blog()
        .edit("Gemfile.lock", "DEPENDENCIES\n", "DEPENDENCIES\n  webmock\n")
        .edit("Gemfile.lock", "  specs:\n", "  specs:\n    webmock (3.41.0)\n")
        .write("app/models/fetcher.rb", FETCHER)
}

// No constant of the gem's: its name is nowhere in the test.
const BARE: &str = r#"require "test_helper"
require "webmock/minitest"

class FetcherTest < ActiveSupport::TestCase
  test "a stub" do
    asked = stub_request(:get, "https://a.test/x").with(headers: { "Accept" => "*/*" }).to_return(body: "one")
    assert_equal "one", Fetcher.get("https://a.test/x")
    assert_requested asked
  end
end
"#;

#[test]
fn a_bare_stub_request_loads_the_gem() {
    app().write("test/models/fetcher_test.rb", BARE).run_test("test/models/fetcher_test.rb").assert_passes();
}

#[test]
fn spinel_carries_an_api_of_its_own_for_the_tests_alone() {
    let (emitted, _errors) = app().write("test/models/fetcher_test.rb", BARE).emit(BuildTarget::Spinel);
    let helper = std::fs::read_to_string(emitted.join("test/test_helper.rb")).unwrap();
    assert!(helper.contains("require_relative \"../runtime/gems/webmock/net_http\"") && !helper.contains("webmock/minitest"), "{helper}");
    assert!(helper.contains("include WebMock::API"));
    assert!(emitted.join("runtime/gems/webmock/webmock.rb").exists());
    // `HttpStub` reads the whole chain.
    let read_whole = BARE.replace("    asked = stub_request", "    WebMock.stub_request").replace(".with(headers: { \"Accept\" => \"*/*\" })", "").replace("    assert_requested asked\n", "");
    let (emitted, _errors) = app().write("test/models/fetcher_test.rb", &read_whole).emit(BuildTarget::Spinel);
    assert!(!emitted.join("runtime/gems/webmock").exists());
}

const SPEC: &str = r#"require "rails_helper"

RSpec.describe Fetcher do
  let(:url) { "https://a.test/x" }

  it "counts" do
    asked = stub_request(:get, url).to_return(status: 200, body: "one")
    expect(asked).not_to have_been_requested
    expect(a_request(:get, url)).not_to have_been_made
    2.times { Fetcher.get(url) }
    expect(asked).to have_been_requested.twice
    expect(a_request(:get, url)).to have_been_made.times(2)
    expect(a_request(:get, url).with(headers: { "Accept" => "*/*" })).to have_been_made.at_least_once
    expect(WebMock).to have_requested(:get, url).with(headers: { "User-Agent" => "Ruby" }).twice
    expect(WebMock).to have_requested(:get, url).with { |request| request.uri.path == "/x" }.at_most_times(2)
    expect(WebMock).not_to have_requested(:post, url)
    expect(WebMock).to have_not_requested(:get, "https://a.test/y")
  end

  it "goes on from a chain" do
    stub_request(:get, url).to_return(body: "one").times(2).then.to_return(body: "two")
    expect(3.times.map { Fetcher.get(url) }).to eq(%w[one one two])
  end

  it "has an empty response of its own" do
    stub_request(:get, url).to_return(status: 200).times(2).then.to_return(body: "next")
    expect(3.times.map { Fetcher.get(url).to_s }).to eq(["", "", "next"])
  end

  it "raises for a body it matches" do
    stub_request(:post, url).with(body: hash_including("a" => 1)).to_raise(IOError)
    expect { Net::HTTP.post(URI.parse(url), "{\"a\":1}", "Content-Type" => "application/json") }.to raise_error(IOError)
  end

  it "has one by default" do
    stub_request(:get, url)
    Fetcher.get(url)
    expect(a_request(:get, url)).to have_been_made
  end
end
"#;

#[test]
fn rspecs_counts_of_requests_are_the_gems() {
    let spec = |text: &str| {
        app()
            .write("roundhouse.yml", "test_paths:\n  - spec/models\n  - spec/requests\n")
            .write("spec/rails_helper.rb", "require \"webmock/rspec\"\n")
            .write("spec/models/fetcher_spec.rb", text)
            .run_test("test/models/models_fetcher_spec_test.rb")
    };
    spec(SPEC).assert_passes();
    for (find, replace) in [("have_been_requested.twice", "have_been_requested"), ("not_to have_requested(:post", "to have_requested(:post"), ("at_least_once", "at_least_times(3)")] {
        let run = spec(&SPEC.replacen(find, replace, 1));
        assert!(run.errors.is_empty(), "{find}: {:?}", run.errors);
        assert!(!run.program_succeeded(), "`{replace}` passed:\n{}\n{}", run.stdout, run.stderr);
    }
}

#[test]
fn the_forms_answer_what_the_gem_does() {
    let forms = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/webmock_forms.rb");
    let run = std::process::Command::new("ruby")
        .args(["-rnet/http", "-rjson", "-rminitest", "-rwebmock", "-e", "include WebMock::API; WebMock.enable!; load ARGV[0]", forms])
        .output()
        .expect("run ruby");
    let out = String::from_utf8_lossy(&run.stdout);
    assert!(out.lines().any(|l| l == "done") && !out.contains("FAIL"), "{out}\n{}", String::from_utf8_lossy(&run.stderr));
}
