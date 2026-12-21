//! A partial whose form reads its record list from a local, rendered with literal lists of two shapes
//! (`[:admin, @article]` and `[@article]`): each render gets a copy of the partial for its shape, and the forms post
//! where Rails' do (`support/form_record_lists/oracle.rb`, Rails 8.1.4 with `load_defaults 8.1`).

const PARTIAL: &str = include_str!("../support/form_record_lists/views/articles/_list_form.html.erb");
const EXPECTED: &str = include_str!("../support/form_record_lists/expected.txt");

fn app() -> super::emit_and_run::Overlay {
    super::emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  namespace :admin do\n    resources :articles\n  end\n")
        .write("app/views/articles/_list_form.html.erb", PARTIAL)
        .write("app/views/articles/edit.html.erb", "<%= render \"list_form\", model: [:admin, @article] %>|<%= render \"list_form\", model: [@article] %>\n")
}

#[test]
fn a_partial_handed_record_lists_posts_where_rails_does() {
    let run = app().run_ruby(&format!(
        r##"EXPECTED = {EXPECTED:?}
want = EXPECTED.lines.map {{ |l| l.split(": ", 2)[1].strip }}
render = ->(article) {{
  io = +""
  Views::Articles.edit_into(io, article, nil, nil)
  io.gsub(/<input type="hidden" name="authenticity_token"[^>]*>/, "").split("|").map(&:strip)
}}
saved = Article.create!(title: "T", body: "A body long enough to validate.")
got = render.(Article.find(saved.id)) + render.(Article.new)
raise "forms:\n#{{got.join("\n")}}\nwant:\n#{{want.join("\n")}}" unless got == want
puts "record lists passed"
"##
    ));
    run.assert_passes();
    assert!(run.stdout.contains("record lists passed"), "{}", run.stdout);
}
