# frozen_string_literal: true
# The questions surfguard_test.rb asks, and how an answer is written down.
#
# surfguard.txt holds the GEM's answers. Regenerate it on Linux, where the
# gem reads a numeric host (`0177.0.0.1`) as this tree's port does:
#
#     gem install surfguard -v 0.3.0
#     ruby -rsurfguard -r./surfguard_answers -e 'puts SurfguardAnswers.rows' > surfguard.txt
#
# Do not hand-write an answer.
module SurfguardAnswers
  # Both sides of each range's boundary, then the malformed spellings.
  V4 = %w[
    0.0.0.0 0.255.255.255 1.0.0.0 9.255.255.255 10.0.0.0 10.255.255.255 11.0.0.0 100.63.255.255 100.64.0.0
    100.127.255.255 100.128.0.0 126.255.255.255 127.0.0.1 127.255.255.255 128.0.0.1 168.63.129.15 168.63.129.16
    168.63.129.17 169.253.255.255 169.254.0.0 169.254.169.254 169.255.0.0 172.15.255.255 172.16.0.0
    172.31.255.255 172.32.0.0 191.255.255.255 192.0.0.0 192.0.0.9 192.0.0.255 192.0.1.0 192.0.2.1 192.0.3.0
    192.31.196.1 192.52.193.1 192.88.98.255 192.88.99.1 192.88.99.2 192.88.100.0 192.167.255.255 192.168.0.1
    192.168.255.255 192.169.0.0 192.175.48.1 198.17.255.255 198.18.0.1 198.19.255.255 198.20.0.0 198.51.99.255
    198.51.100.1 198.51.101.0 203.0.112.255 203.0.113.1 203.0.114.0 223.255.255.255 224.0.0.1 239.255.255.255
    240.0.0.1 255.255.255.255 8.8.8.8 1.1.1.1 93.184.216.34 142.250.185.206
  ].freeze
  V6 = %w[
    :: ::1 ::2 ::a00:1 ::0.0.0.8 ::127.0.0.1 ::ffff:8.8.8.8 ::ffff:10.0.0.1 ::ffff:127.0.0.1 ::ffff:0:8.8.8.8
    ::ffff:0:10.0.0.1 ::ffff:0:a9fe:a9fe ::ffff:0:168.63.129.16 64:ff9b::8.8.8.8 64:ff9b::a00:5 64:ff9b::a9fe:a9fe
    64:ff9b::168.63.129.16 64:ff9b:1::1 64:ff9b:1:ffff::1 64:ff9b:2::1 100::1 100:0:0:1::1 100:0:0:2::1 2000::1
    2001::1 2001:1::1 2001:1::2 2001:1::3 2001:2::1 2001:3::1 2001:4:112::1 2001:4:113::1 2001:10::1 2001:20::1
    2001:30::1 2001:1ff:ffff::1 2001:200::1 2001:db8::1 2001:4860:4860::8888 2002::1 2002:7f00:1:: 2003::1
    2003:4000::1 2400:cb00::1 2410::1 2420::1 2606:4700:4700::1111 2610::1 2610:200::1 2620:4f:8000::1
    2620:fe::fe 2630::1 2640::1 2800::1 2810::1 2a00:1450::1 2a10::1 2a20::1 2c00::1 2c10::1 3000::1 3ffe::1
    3fff::1 3fff:1000::1 4000::1 5f00::1 5f01::1 6000::1 e000::1 fc00::1 fd00:ec2::254 fdff::1 fe00::1 fe80::1
    febf::1 fec0::1 ff00::1 ff02::1
  ].freeze
  MALFORMED = [
    "", "nope", "1.2.3", "1.2.3.4.5", "256.1.1.1", "012.0.0.1", "1.2.3.4 ", " 1.2.3.4", "1.2.3.4/32", "8.8.8.8/24",
    "0.0.0.0/0", "127.0.0.1/1", "::/0", "::1/0", "2606:4700::/32", "2606:4700:4700::1111/128", "fe80::1%eth0",
    "1::2::3", "8.8.8.8/33", "8.8.8.8/", "8.8.8.8/08"
  ].freeze

  ANSWERS = {
    "public.test" => %w[8.8.8.8],
    "mixed.test" => %w[2606:4700:4700::1111 8.8.8.8 10.0.0.1],
    "v6first.test" => %w[2606:4700:4700::1111 8.8.8.8],
    "private.test" => %w[10.0.0.1 fd00::1],
    "wire.test" => %w[168.63.129.16],
    "translated.test" => %w[64:ff9b::a00:1],
    "repeated.test" => %w[8.8.8.8 8.8.8.8 1.1.1.1],
    "malformed.test" => %w[8.8.8.8 nope],
    "many.test" => Array.new(300) { |i| "8.8.#{i / 256}.#{i % 256}" },
    "none.test" => []
  }.freeze
  HOSTS = ANSWERS.keys + %w[
    error.test 8.8.8.8 10.0.0.1 127.1 1.1 8.8.2056 2130706433 134744072 0x7f000001 0x08080808 0x7f.1 0x8.0x8.0x8.0x8
    0X8.8.8.8 0177.0.0.1 010.8.8.8 08.8.8.8 0 00 4294967295 4294967296 256.1.1.1 8.8.8.8. 8.8.8 8.8.65536
    8.16777216 99999999999999999999 0x1ffffffff 0x ::1 2606:4700:4700::1111 ::ffff:8.8.8.8 1:2 fe80::1%1 a..b
    .public.test -a.test a-.test under_score.test a%00b
  ] + ["", ".", "pub lic.test", "public.test\0", "a" * 64 + ".test", "a" * 300, nil]
  URLS = [
    "https://public.test/", "https://mixed.test/", "https://private.test/", "https://none.test/", "https://error.test/",
    "https://malformed.test/", "https://8.8.8.8:8443/p?q=1", "https://127.1/", "https://[::1]/",
    "https://[2606:4700:4700::1111]:8443/", "https://user:pw@public.test/#x", "https://[v1.x]/", "https:///x",
    "mailto:a@b", "//public.test/x", "http://a b/", "nope", "", nil
  ].freeze
  NETWORKS = ["8.8.8.0/24", "8.8.8.8/32", "9.0.0.0/8", "8.8.8.8", "8.8.8.0/33", "nope", "fe80::1%1/64"].freeze

  def self.rows
    with_answers { addresses + hosts + urls + networks }
  end

  def self.addresses
    denying = Surfguard::Policy.default.deny("8.8.8.0/24", "2606:4700::/32", "93.0.0.0/8")
    policies = [:default, :iana_special_use, denying, denying.iana_special_use]
    (V4 + V6 + MALFORMED + generated).map do |address|
      "address #{address.inspect} #{policies.map { |policy| Surfguard.blocked_address?(address, policy: policy) ? 1 : 0 }.join}"
    end
  end

  def self.hosts
    HOSTS.map { |host| "host #{host.inspect} #{answer { Surfguard.resolve_public_ips(host) }}" }
  end

  def self.urls
    URLS.map do |url|
      "url #{url.inspect} #{answer { Surfguard.resolve_public_ip(url) }} #{answer { Surfguard.enforce_public_ip(url) }} " \
        "#{answer { Surfguard.resolvable_public_ip?(url) }}"
    end
  end

  def self.networks
    NETWORKS.map do |network|
      "deny #{network.inspect} #{answer { Surfguard.blocked_address?("8.8.8.8", policy: Surfguard::Policy.default.deny(network)) }}"
    end + ["policy :other #{answer { Surfguard.blocked_address?("8.8.8.8", policy: :other) }}"]
  end

  def self.generated
    rng = Random.new(20261225)
    heads = %w[2001 2002 2400 2606 2a00 64 100 0 fe80 fc00 3fff 5f00]
    Array.new(400) { Array.new(4) { rng.rand(256) }.join(".") } + Array.new(400) {
      [heads[rng.rand(heads.length)], *Array.new(7) { rng.rand(3) == 0 ? "0" : rng.rand(65536).to_s(16) }].join(":")
    }
  end

  def self.answer
    expand(yield).inspect
  rescue Surfguard::Violation, Surfguard::Unresolvable, ArgumentError => e
    "#{e.class.name}(#{e.message})"
  end

  # The port writes an IPv6 address in full.
  def self.expand(value)
    return value.map { |item| expand(item) } if value.is_a?(Array)
    return value if !value.is_a?(String) || !value.include?(":")
    head, tail = value.split("::", 2)
    left = head.split(":")
    right = tail.nil? ? [] : tail.split(":")
    (left + ["0"] * (8 - left.length - right.length) + right).map { |group| group.rjust(4, "0") }.join(":")
  end

  def self.with_answers
    real = Resolv.method(:getaddresses)
    Resolv.define_singleton_method(:getaddresses) do |host|
      raise Resolv::ResolvError, "no" if host == "error.test"
      SurfguardAnswers::ANSWERS.fetch(host, [])
    end
    yield
  ensure
    Resolv.define_singleton_method(:getaddresses, real)
  end
end
