//! A concern's `included do; private :token; end` marks the methods the
//! model has at the `include`. What the body does after it is Ruby's to
//! order: an `attr_*` defines the method again, public, and an alias
//! copies the visibility in effect at its line. The expected values are
//! ActiveRecord 8.1.4.1's for the same bodies.

use super::emit_and_run;

const HIDDEN: &str = "module Hidden\n  extend ActiveSupport::Concern\n\n  included do\n    private :token\n  end\nend\n";

#[test]
fn a_later_accessor_or_alias_reads_the_marker_as_ruby_does() {
    for (body, public, private) in [
        ("def token = 1\n  include Hidden\n  attr_reader :token", &["token"][..], &[][..]),
        ("def token = 1\n  include Hidden\n  alias_method :exposed, :token", &[], &["token", "exposed"]),
        ("def token = 1\n  include Hidden\n  alias_method :exposed, :token\n  alias_method :twice, :exposed", &[], &["token", "exposed", "twice"]),
        ("def token = 1\n  alias_method :exposed, :token\n  include Hidden", &["exposed"], &["token"]),
        ("def token = 1\n  include Hidden\n  alias_method :exposed, :token\n  def exposed = 2", &["exposed"], &["token"]),
        ("def token = 1\n  include Hidden\n  def token = 2\n  alias_method :exposed, :token", &["token", "exposed"], &[]),
        ("def token = 1\n  include Hidden\n  alias_method :exposed, :token\n  public :exposed", &["exposed"], &["token"]),
    ] {
        let script = format!(
            "raise 'public' unless {public:?}.all? {{ |name| Article.public_method_defined?(name) }}\n\
             raise 'private' unless {private:?}.all? {{ |name| Article.private_method_defined?(name) }}\n"
        );
        emit_and_run::real_blog()
            .write("app/models/concerns/hidden.rb", HIDDEN)
            .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord\n  {body}\n"))
            .run_ruby(&script)
            .assert_passes();
    }
}
