# frozen_string_literal: true
# The Surfguard port against the gem it ports.
#
# A FRAMEWORK test (`tests/runtime_ruby_unit.rs` runs every file under
# `runtime/ruby/test/` on each `cargo test`), not one that ships into an
# emitted tree.
#
# The expectations are surfguard 0.3.0's own answers, in
# `fixtures/surfguard.txt`; `fixtures/surfguard_answers.rb` says how to
# regenerate them. An address wrongly called public is a fetch that should
# not have happened, and nothing raises.
require_relative "test_helper"
require_relative "../surfguard"
require_relative "../resolv" unless defined?(Resolv)
require_relative "fixtures/surfguard_answers"

class SurfguardTest < Minitest::Test
  FIXTURE = File.readlines(File.join(__dir__, "fixtures", "surfguard.txt"), chomp: true).freeze

  def test_every_answer_is_the_gems
    rows = SurfguardAnswers.rows
    assert_equal FIXTURE.length, rows.length
    mismatches = FIXTURE.zip(rows).reject { |want, got| want == got }
    assert_empty mismatches.first(10)
  end

  # A fixture of blocked rows alone would pass a guard that refuses everything.
  def test_the_fixture_holds_both_answers
    addresses = FIXTURE.grep(/\Aaddress/)
    assert_operator addresses.count { |row| row.end_with?(" 0000") }, :>, 300
    assert_operator addresses.count { |row| row.end_with?(" 1111") }, :>, 300
    assert_operator addresses.count { |row| row.match?(/ 0[01]{2}1\z/) }, :>, 10
  end

  def test_an_ipaddr_is_classified_as_its_text
    refute Surfguard.blocked_address?(IPAddr.new("8.8.8.8"))
    assert Surfguard.blocked_address?(IPAddr.new("10.0.0.1"))
    assert Surfguard.blocked_address?(IPAddr.new("8.8.8.0/24"))
    assert_equal ["8.8.8.8"], Surfguard.resolve_public_ips(IPAddr.new("8.8.8.8"))
    assert_equal [], Surfguard.resolve_public_ips(IPAddr.new("0.0.0.0/0"))
  end

  def test_deriving_a_policy_leaves_the_first_one_alone
    first = Surfguard::Policy.default.deny("8.8.8.0/24")
    second = first.deny(IPAddr.new("1.1.1.0/24"))
    refute first.denied?(IPAddr.new("1.1.1.1"))
    assert second.denied?(IPAddr.new("1.1.1.1"))
    assert second.denied?(IPAddr.new("8.8.8.8"))
    refute second.iana_special_use?
    assert second.iana_special_use.iana_special_use?
  end

  def test_a_policy_keeps_its_own_copy_of_a_network
    network = IPAddr.new("8.8.8.0/24")
    policy = Surfguard::Policy.default.deny(network)
    # The stdlib's IPAddr has no `octets`; the port's hands out its own array.
    skip unless network.respond_to?(:octets)
    network.octets[0] = 1
    assert policy.denied?(IPAddr.new("8.8.8.8"))
    refute policy.denied?(IPAddr.new("8.8.9.8"))
  end

  # A denied network is refused inside a translation too.
  def test_a_denied_network_is_refused_as_an_embedded_address
    policy = Surfguard::Policy.default.deny("8.8.8.0/24")
    refute Surfguard.blocked_address?("64:ff9b::8.8.8.8")
    assert Surfguard.blocked_address?("64:ff9b::8.8.8.8", policy: policy)
  end
end
