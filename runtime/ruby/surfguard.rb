# frozen_string_literal: true
# Surfguard — the SSRF address policy of basecamp/surfguard (MIT), ported
# from 0.3.0. campfire, fizzy and writebook classify a fetch target with it.
#
# A PORT, because Spinel cannot compile the gem as it is: it reads IPAddr's
# instance variables through `bind_call`, and IPAddr's 128-bit `to_i`, which
# `runtime/ruby/ipaddr.rb` exists to avoid.
#
# THE RULES ARE THE GEM'S. Every range is copied from it, and
# `test/fixtures/surfguard.txt` holds the gem's own answers, which
# `test/surfguard_test.rb` asks this file for. An address wrongly called
# public is a fetch that should not have happened.
#
# ONE VERSION, WHATEVER THE APP LOCKS. A later release refuses more than an
# earlier one, apart from the new `policy:`, so an app on 0.1 gets answers
# at least as strict as its own gem's.
#
# WHAT DIFFERS FROM THE GEM:
#
# * An address in brackets (`[::1]`) and a dotted netmask are refused by
#   this tree's IPAddr, so they count as blocked. The gem admits a public
#   one.
# * The gem defends itself against a caller's own subclass of String or
#   IPAddr. This file does not.
require_relative "ipaddr"
require "uri"

module Surfguard
  # A host that resolves to an address we refuse.
  class Violation < StandardError
  end

  # The host answered with no address at all. Deliberately NOT a
  # Violation: nothing was refused, the lookup came back empty, which is
  # usually transient. A caller that retires an endpoint on a Violation
  # must not retire it on one bad DNS minute.
  class Unresolvable < StandardError
  end

  # Input that names no host. Internal: each entry point answers it closed.
  class InvalidInput < ArgumentError
  end

  UNRESOLVABLE_MESSAGE = "Host could not be resolved"
  BLOCKED_MESSAGE = "Refusing blocked address"
  MALFORMED_MESSAGE = "Refusing malformed address"
  MAX_HOST_BYTES = 255
  MAX_ADDRESSES = 256

  # An address policy a caller derives and passes as `policy:`. Each
  # derivation returns a new policy, so a shared one never changes. A denied
  # network is refused ahead of every other rule, including as the IPv4
  # address inside a NAT64 or SIIT translation.
  class Policy
    def self.default
      new(false, [])
    end

    def self.iana_special_use
      new(true, [])
    end

    def initialize(iana_special_use, denied_networks)
      @iana_special_use = iana_special_use
      @denied_networks = denied_networks
    end

    def iana_special_use
      Policy.new(true, @denied_networks)
    end

    def deny(*networks)
      Policy.new(@iana_special_use, @denied_networks + networks.map { |network| Surfguard.network(network) })
    end

    def iana_special_use?
      @iana_special_use
    end

    def denied?(ip)
      @denied_networks.any? { |network| network.include?(ip) }
    end
  end

  # IANA's IPv6 Global Unicast rows with Status=ALLOCATED. An IPv6 address
  # outside them is refused.
  IANA_ALLOCATED_IPV6_UNICAST = [
    IPAddr.new("2001::/23"),
    IPAddr.new("2001:200::/23"),
    IPAddr.new("2001:400::/23"),
    IPAddr.new("2001:600::/23"),
    IPAddr.new("2001:800::/22"),
    IPAddr.new("2001:c00::/23"),
    IPAddr.new("2001:e00::/23"),
    IPAddr.new("2001:1200::/23"),
    IPAddr.new("2001:1400::/22"),
    IPAddr.new("2001:1800::/23"),
    IPAddr.new("2001:1a00::/23"),
    IPAddr.new("2001:1c00::/22"),
    IPAddr.new("2001:2000::/19"),
    IPAddr.new("2001:4000::/23"),
    IPAddr.new("2001:4200::/23"),
    IPAddr.new("2001:4400::/23"),
    IPAddr.new("2001:4600::/23"),
    IPAddr.new("2001:4800::/23"),
    IPAddr.new("2001:4a00::/23"),
    IPAddr.new("2001:4c00::/23"),
    IPAddr.new("2001:5000::/20"),
    IPAddr.new("2001:8000::/19"),
    IPAddr.new("2001:a000::/20"),
    IPAddr.new("2001:b000::/20"),
    IPAddr.new("2002::/16"),
    IPAddr.new("2003::/18"),
    IPAddr.new("2400::/12"),
    IPAddr.new("2410::/12"),
    IPAddr.new("2600::/12"),
    IPAddr.new("2610::/23"),
    IPAddr.new("2620::/23"),
    IPAddr.new("2630::/12"),
    IPAddr.new("2800::/12"),
    IPAddr.new("2a00::/12"),
    IPAddr.new("2a10::/12"),
    IPAddr.new("2c00::/12")
  ].freeze

  # IPv4 ranges that are never a fetch target. 168.63.129.16 is Azure's
  # wire server, a public address that answers from inside.
  DISALLOWED_IPV4 = [
    IPAddr.new("0.0.0.0/8"),
    IPAddr.new("10.0.0.0/8"),
    IPAddr.new("100.64.0.0/10"),
    IPAddr.new("127.0.0.0/8"),
    IPAddr.new("168.63.129.16/32"),
    IPAddr.new("169.254.0.0/16"),
    IPAddr.new("172.16.0.0/12"),
    IPAddr.new("192.0.0.0/24"),
    IPAddr.new("192.0.2.0/24"),
    IPAddr.new("192.88.99.0/24"),
    IPAddr.new("192.168.0.0/16"),
    IPAddr.new("198.18.0.0/15"),
    IPAddr.new("198.51.100.0/24"),
    IPAddr.new("203.0.113.0/24"),
    IPAddr.new("224.0.0.0/4"),
    IPAddr.new("240.0.0.0/4")
  ].freeze

  # IPv6 ranges beyond what `private?`, `loopback?` and `link_local?` cover.
  DISALLOWED_IPV6 = [
    IPAddr.new("::/128"),
    IPAddr.new("100::/64"),
    IPAddr.new("100:0:0:1::/64"),
    IPAddr.new("2001::/32"),
    IPAddr.new("2001:2::/48"),
    IPAddr.new("2001:db8::/32"),
    IPAddr.new("2002::/16"),
    IPAddr.new("3fff::/20"),
    IPAddr.new("5f00::/16"),
    IPAddr.new("fec0::/10"),
    IPAddr.new("ff00::/8")
  ].freeze

  # Every prefix of IANA's IPv4 special-purpose registry, for the
  # `:iana_special_use` policy.
  IANA_SPECIAL_USE_IPV4 = [
    IPAddr.new("0.0.0.0/8"),
    IPAddr.new("0.0.0.0/32"),
    IPAddr.new("10.0.0.0/8"),
    IPAddr.new("100.64.0.0/10"),
    IPAddr.new("127.0.0.0/8"),
    IPAddr.new("169.254.0.0/16"),
    IPAddr.new("172.16.0.0/12"),
    IPAddr.new("192.0.0.0/24"),
    IPAddr.new("192.0.0.0/29"),
    IPAddr.new("192.0.0.8/32"),
    IPAddr.new("192.0.0.9/32"),
    IPAddr.new("192.0.0.10/32"),
    IPAddr.new("192.0.0.170/32"),
    IPAddr.new("192.0.0.171/32"),
    IPAddr.new("192.0.2.0/24"),
    IPAddr.new("192.31.196.0/24"),
    IPAddr.new("192.52.193.0/24"),
    IPAddr.new("192.88.99.0/24"),
    IPAddr.new("192.88.99.2/32"),
    IPAddr.new("192.168.0.0/16"),
    IPAddr.new("192.175.48.0/24"),
    IPAddr.new("198.18.0.0/15"),
    IPAddr.new("198.51.100.0/24"),
    IPAddr.new("203.0.113.0/24"),
    IPAddr.new("240.0.0.0/4"),
    IPAddr.new("255.255.255.255/32")
  ].freeze

  # The same for IPv6.
  IANA_SPECIAL_USE_IPV6 = [
    IPAddr.new("::1/128"),
    IPAddr.new("::/128"),
    IPAddr.new("::ffff:0:0/96"),
    IPAddr.new("64:ff9b::/96"),
    IPAddr.new("64:ff9b:1::/48"),
    IPAddr.new("100::/64"),
    IPAddr.new("100:0:0:1::/64"),
    IPAddr.new("2001::/23"),
    IPAddr.new("2001::/32"),
    IPAddr.new("2001:1::1/128"),
    IPAddr.new("2001:1::2/128"),
    IPAddr.new("2001:1::3/128"),
    IPAddr.new("2001:2::/48"),
    IPAddr.new("2001:3::/32"),
    IPAddr.new("2001:4:112::/48"),
    IPAddr.new("2001:10::/28"),
    IPAddr.new("2001:20::/28"),
    IPAddr.new("2001:30::/28"),
    IPAddr.new("2001:db8::/32"),
    IPAddr.new("2002::/16"),
    IPAddr.new("2620:4f:8000::/48"),
    IPAddr.new("3fff::/20"),
    IPAddr.new("5f00::/16"),
    IPAddr.new("fc00::/7"),
    IPAddr.new("fe80::/10")
  ].freeze

  IETF_PROTOCOL_ASSIGNMENTS = IPAddr.new("2001::/23")
  GLOBALLY_REACHABLE_IETF_ASSIGNMENTS = [
    IPAddr.new("2001:3::/32"),
    IPAddr.new("2001:4:112::/48")
  ].freeze
  # Fixed /96 translations: the IPv4 target is in the last four octets.
  NAT64_WELL_KNOWN = IPAddr.new("64:ff9b::/96")
  IPV4_TRANSLATABLE = IPAddr.new("::ffff:0:0:0/96")
  # Refused whole, not decoded: a prefix inside it can be /32 to /96, so the
  # address does not say where the embedded IPv4 is (RFC 6052, 2.2).
  NAT64_LOCAL_USE = IPAddr.new("64:ff9b:1::/48")
  IPV4_COMPATIBLE = IPAddr.new("::/96")

  # Every admitted address, IPv4 ahead of IPv6, the resolver's order kept
  # within each family. Empty for malformed input and for a host whose
  # addresses are all blocked; `Unresolvable` for one that has none.
  def self.resolve_public_ips(host, policy: :default)
    rules = policy_for(policy)
    v4 = []
    v6 = []
    resolve(host).each do |ip|
      if !blocked_ipaddr?(ip, rules)
        if ip.ipv4?
          v4 << ip.to_s
        else
          v6 << ip.to_s
        end
      end
    end
    v4 + v6
  rescue InvalidInput
    []
  end

  # True only when the URL's host resolves and every answer is admitted.
  def self.resolvable_public_ip?(url, policy: :default)
    rules = policy_for(policy)
    resolve(host_of(url)).none? { |ip| blocked_ipaddr?(ip, rules) }
  rescue InvalidInput, Unresolvable
    false
  end

  def self.enforce_public_ip(url, policy: :default)
    rules = policy_for(policy)
    if resolve(host_of(url)).any? { |ip| blocked_ipaddr?(ip, rules) }
      raise Violation, BLOCKED_MESSAGE
    end
    nil
  rescue InvalidInput
    raise Violation, MALFORMED_MESSAGE
  end

  # The resolver's first address, or nil when any answer is blocked. Not
  # `resolve_public_ips(…).first`: one private answer refuses the host.
  def self.resolve_public_ip(url, policy: :default)
    rules = policy_for(policy)
    addresses = resolve(host_of(url))
    return nil if addresses.any? { |ip| blocked_ipaddr?(ip, rules) }
    addresses[0].to_s
  rescue InvalidInput
    nil
  end

  # One endpoint, an IPAddr or its text. Malformed text and a network are
  # blocked.
  def self.blocked_address?(ip, policy: :default)
    rules = policy_for(policy)
    address = address_of(ip)
    return true if address.nil?
    blocked_ipaddr?(address, rules)
  end

  def self.policy_for(policy)
    return policy if policy.is_a?(Policy)
    return Policy.default if policy == :default
    return Policy.iana_special_use if policy == :iana_special_use
    raise ArgumentError, "unknown policy"
  end

  # A network a policy denies: "address/length", or an IPAddr.
  def self.network(value)
    # Not the caller's own object: its octets can be changed later, and the policy with them.
    return IPAddr.new("#{value}/#{value.prefix}") if value.is_a?(IPAddr)
    text = value.to_s
    raise ArgumentError, "invalid network" if !text.match?(%r{\A[0-9A-Fa-f:.]+/[0-9]{1,3}\z})
    IPAddr.new(text)
  rescue IPAddr::Error
    raise ArgumentError, "invalid network"
  end

  # The branch order is the gem's: the embedded forms DNS never answers with
  # are refused first, whatever they wrap.
  def self.blocked_ipaddr?(ip, rules)
    # Not left to the ranges: 0.0.0.0/0 is inside none of them, and `to_s` drops the prefix, so it would pass as 0.0.0.0.
    return true if !host_address?(ip)
    return true if rules.denied?(ip)
    return true if rules.iana_special_use? && iana_special_use?(ip)
    return true if ip.ipv4_mapped? || IPV4_COMPATIBLE.include?(ip)
    return disallowed_ipv4?(ip, rules) if ip.ipv4?
    return true if NAT64_LOCAL_USE.include?(ip)
    if NAT64_WELL_KNOWN.include?(ip) || IPV4_TRANSLATABLE.include?(ip)
      return disallowed_ipv4?(embedded_ipv4(ip), rules)
    end
    disallowed_ipv6?(ip)
  end

  def self.iana_special_use?(ip)
    return IANA_SPECIAL_USE_IPV4.any? { |range| range.include?(ip) } if ip.ipv4?
    IANA_SPECIAL_USE_IPV6.any? { |range| range.include?(ip) }
  end

  def self.disallowed_ipv4?(ip, rules)
    return true if rules.denied?(ip)
    return true if rules.iana_special_use? && iana_special_use?(ip)
    return true if ip.private? || ip.loopback? || ip.link_local?
    DISALLOWED_IPV4.any? { |range| range.include?(ip) }
  end

  def self.disallowed_ipv6?(ip)
    return false if GLOBALLY_REACHABLE_IETF_ASSIGNMENTS.any? { |range| range.include?(ip) }
    return true if ip.private? || ip.loopback? || ip.link_local?
    return true if IETF_PROTOCOL_ASSIGNMENTS.include?(ip)
    return true if DISALLOWED_IPV6.any? { |range| range.include?(ip) }
    IANA_ALLOCATED_IPV6_UNICAST.none? { |range| range.include?(ip) }
  end

  def self.host_address?(ip)
    ip.prefix == ip.octets.length * 8
  end

  def self.embedded_ipv4(ip)
    o = ip.octets
    IPAddr.new("#{o[12]}.#{o[13]}.#{o[14]}.#{o[15]}")
  end

  # nil for anything that is not one address.
  def self.address_of(value)
    return (host_address?(value) ? value : nil) if value.is_a?(IPAddr)
    return nil if !value.is_a?(String)
    begin
      ip = IPAddr.new(value)
      host_address?(ip) ? ip : nil
    rescue IPAddr::Error
      nil
    end
  end

  # Every address the host answers with, repeats dropped.
  def self.resolve(host)
    if host.is_a?(IPAddr)
      raise InvalidInput, MALFORMED_MESSAGE if !host_address?(host)
      return [ host ]
    end
    raise InvalidInput, MALFORMED_MESSAGE if !host.is_a?(String)
    check_host(host)
    literal = numeric_address(host)
    return [ literal ] if !literal.nil?

    begin
      answers = Resolv.getaddresses(host)
    rescue Resolv::ResolvError, Resolv::ResolvTimeout, SocketError, SystemCallError, IOError
      raise Unresolvable, UNRESOLVABLE_MESSAGE
    end
    raise Unresolvable, UNRESOLVABLE_MESSAGE if answers.empty? || answers.length > MAX_ADDRESSES
    out = []
    seen = []
    answers.each do |answer|
      ip = address_of(answer)
      # Not skipped: an answer that cannot be judged makes the whole set unusable.
      raise Unresolvable, UNRESOLVABLE_MESSAGE if ip.nil?
      text = ip.to_s
      if !seen.include?(text)
        seen << text
        out << ip
      end
    end
    out
  end

  # The host of a URL, without an IPv6 address's brackets.
  def self.host_of(url)
    raise InvalidInput, MALFORMED_MESSAGE if !url.is_a?(String)
    begin
      host = URI.parse(url).host
    rescue URI::InvalidURIError
      raise InvalidInput, MALFORMED_MESSAGE
    end
    raise InvalidInput, MALFORMED_MESSAGE if host.nil? || host.empty?
    raise InvalidInput, MALFORMED_MESSAGE if host.match?(/\A\[v[0-9A-F]+\./i)
    host.delete_prefix("[").delete_suffix("]")
  end

  def self.check_host(host)
    raise InvalidInput, MALFORMED_MESSAGE if host.empty? || host.bytesize > MAX_HOST_BYTES
    raise InvalidInput, MALFORMED_MESSAGE if !host.ascii_only? || host.include?("%") || host.include?("\0")
    return if host.include?(":") || host.include?("/")
    name = host.end_with?(".") ? host[0, host.length - 1] : host
    labels = name.split(".", -1)
    raise InvalidInput, MALFORMED_MESSAGE if labels.empty?
    labels.each do |label|
      if label.bytesize > 63 || !label.match?(/\A[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?\z/)
        raise InvalidInput, MALFORMED_MESSAGE
      end
    end
    nil
  end

  # The address a numeric host names, or nil for a name to look up. The
  # spellings are inet_aton's, which a connection would accept: 127.1,
  # 0x7f000001, 2130706433, and a leading zero for octal.
  def self.numeric_address(host)
    if host.include?(":") || host.include?("/")
      ip = address_of(host)
      raise InvalidInput, MALFORMED_MESSAGE if ip.nil?
      return ip
    end
    # Not looked up: "8.8.8.8." is no name, and a resolver may still answer it.
    raise InvalidInput, MALFORMED_MESSAGE if host.match?(/\A(?:(?:0[xX][0-9A-Fa-f]+|[0-9]+)\.){1,4}\z/)
    parts = host.split(".", -1)
    return nil if parts.length > 4 || !parts.all? { |part| part.match?(/\A(?:0[xX][0-9A-Fa-f]+|[0-9]+)\z/) }
    value = 0
    parts.each_with_index do |part, i|
      number = numeric_part(part)
      last = i == parts.length - 1
      limit = last ? 256**(5 - parts.length) : 256
      raise InvalidInput, MALFORMED_MESSAGE if number < 0 || number >= limit
      value += last ? number : number * 256**(3 - i)
    end
    IPAddr.new("#{(value >> 24) & 255}.#{(value >> 16) & 255}.#{(value >> 8) & 255}.#{value & 255}")
  end

  # -1 for a digit its base does not have (08), or for a number no address
  # part can hold.
  def self.numeric_part(part)
    return part.length > 12 ? -1 : part.to_i(16) if part.start_with?("0x") || part.start_with?("0X")
    return -1 if part.length > 14
    return part.to_i if part == "0" || !part.start_with?("0")
    part.match?(/\A[0-7]+\z/) ? part.to_i(8) : -1
  end
end
