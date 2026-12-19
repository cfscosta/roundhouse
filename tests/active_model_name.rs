//! `ActiveModel::Name.new(self, nil, "Post")` in a form object, Rails' way to answer `model_name` as another model.
//! The runtime's `Name` takes the six derived forms, so the Rails call raised ArgumentError (given 3, expected 6) the
//! first time the form was built. The forms are the ones Rails derives from the literal name.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

#[test]
fn a_form_object_names_itself_as_another_model() {
    let run = emit_and_run::real_blog()
        .write(
            "app/models/article_form.rb",
            "class ArticleForm\n  def self.model_name\n    ActiveModel::Name.new(self, nil, \"Blog::Article\")\n  end\nend\n",
        )
        .run_ruby(
            "n = ArticleForm.model_name\nputs [n.to_s, n.param_key, n.route_key, n.element, n.human, n.i18n_key].inspect\n",
        );

    assert!(run.program_succeeded(), "{}\n{}", run.stdout, run.stderr);
    assert_eq!(run.stdout, "[\"Blog::Article\", \"blog_article\", \"blog_articles\", \"article\", \"Article\", :\"blog/article\"]\n");
}
