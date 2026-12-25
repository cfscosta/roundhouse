//! `form.grouped_collection_select`, and `collection_select`'s options read at render, against what Rails 8.1.4 renders of
//! the same template (`grouped_collection_select/oracle.rb`).

use super::emit_and_run::{Overlay, real_blog};

pub fn app() -> Overlay {
    real_blog().write("app/views/articles/_form.html.erb", include_str!("grouped_collection_select/_form.html.erb"))
}

pub fn script() -> String {
    format!(
        r##"{}
WANT = {:?}
# Options stand without a break between them here, and a select's own attributes in another order, in every select.
def even(html) = html.gsub("</option>\n", "</option>").gsub(/<select ([^>]*)>/) {{ |tag| "<select " + tag[8..-2].scan(/[^\s=]+(?:="[^"]*")?/).sort.join(" ") + ">" }}
io = +""
Views::Articles.form_into(io, Article.find_by!(title: "ann"), nil, nil)
got = even(io[io.index("<label")...io.index("</form>")]).split("\n")
want = even(WANT).split("\n")
apart = want.zip(got).reject {{ |line, have| line == have }}
raise apart.map {{ |line, have| "want #{{line}}\n got #{{have}}" }}.join("\n") unless apart.empty? && got.length == want.length
puts "grouped selects passed"
"##,
        include_str!("grouped_collection_select/records.rb"),
        include_str!("grouped_collection_select/rails.html")
    )
}
