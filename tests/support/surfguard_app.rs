//! `Surfguard` with a `policy:`, as campfire, fizzy and writebook call it: a
//! policy the app derives and shares, `:iana_special_use`, and the URL form.
//! No name is looked up: every host is an address.

use super::emit_and_run;

const GUARD: &str = r#"class OutboundGuard
  POLICY = Surfguard::Policy.default.deny("8.8.8.0/24")

  def self.pinned(host)
    Surfguard.resolve_public_ips(host, policy: POLICY).first
  end

  def self.blocked?(ip)
    Surfguard.blocked_address?(ip, policy: POLICY)
  end

  def self.strictly_blocked?(ip)
    Surfguard.blocked_address?(ip, policy: :iana_special_use)
  end

  def self.for_url(url)
    Surfguard.resolve_public_ip(url, policy: POLICY.iana_special_use)
  end
end
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/outbound_guard.rb", GUARD)
}

pub const ASSERTIONS: &str = r##"got = [OutboundGuard.pinned("1.1.1.1"), OutboundGuard.pinned("8.8.8.8"), OutboundGuard.pinned("127.1")]
raise got.inspect unless got == ["1.1.1.1", nil, nil]
blocked = [OutboundGuard.blocked?("1.1.1.1"), OutboundGuard.blocked?("168.63.129.16"), OutboundGuard.blocked?("0.0.0.0/0"),
           OutboundGuard.blocked?("8.8.8.8"), OutboundGuard.blocked?("192.52.193.1"), OutboundGuard.strictly_blocked?("192.52.193.1")]
raise blocked.inspect unless blocked == [false, true, true, true, false, true]
urls = [OutboundGuard.for_url("https://1.1.1.1:8443/hook"), OutboundGuard.for_url("https://8.8.8.8/hook"), OutboundGuard.for_url("https://[::1]/"),
        OutboundGuard.for_url("https://192.52.193.1/")]
raise urls.inspect unless urls == ["1.1.1.1", nil, nil, nil]
puts "surfguard policy passed"
"##;
