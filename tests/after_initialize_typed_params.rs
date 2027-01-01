//! `Model.new(note_params)` and `create` build the record through a typed
//! factory (`from_params`). Rails assigns the attributes and then runs the
//! `after_initialize` callbacks; the factory ran them first, so a slug made
//! of the title was made of nothing. Every answer is compared with Rails'.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;
#[path = "support/prerequisite.rs"]
mod prerequisite;

const SCHEMA: &str = "ActiveRecord::Schema.define do
  create_table :notes do |t|
    t.string :title
    t.string :slug
    t.string :state, default: \"open\"
    t.integer :size
    t.integer :runs
  end
  create_table :tags do |t|
    t.string :name
    t.string :code
    t.string :seen
  end
  create_table :users do |t|
    t.string :name
  end
  create_table :items do |t|
    t.string :title
    t.string :label
    t.integer :user_id
  end
  create_table :sized_items do |t|
    t.string :title
    t.integer :size
  end
  create_table :plain_items do |t|
    t.string :title
  end
  create_table :made_items do |t|
    t.string :title
  end
  create_table :sealed_items do |t|
    t.string :title
    t.integer :user_id
  end
end
";

const NOTE: &str = "class Note < ApplicationRecord
  after_initialize :fill

  private

  def fill
    self.slug ||= title.to_s.downcase
    self.size ||= 5
    self.runs = runs.to_i + 1 if new_record?
  end
end
";

const TAG: &str = "class Tag < ApplicationRecord
  after_initialize(if: :new_record?) { self.seen = changed.sort.join(\",\") }
  after_initialize { self.code ||= name.to_s.upcase }
end
";

const USER: &str = "class User < ApplicationRecord
  has_many :items
  has_many :sealed_items
  has_many :greeted_items, class_name: \"Item\", before_add: :greet

  def greet(item)
    item.label = item.label.to_s + \" by \" + name
  end
end
";

// Reads what is assigned after the params: the owner, or a merged key.
const ITEM: &str = "class Item < ApplicationRecord
  belongs_to :user, optional: true
  after_initialize do
    self.label = user_id.to_i > 0 ? \"owned \" + title.to_s : \"alone\"
    self.user_id = 77 if title == \"Moved\"
  end

  def user_id=(value)
    @owner_writes = owner_writes + 1
    super
  end

  def owner_writes = @owner_writes.to_i
end
";

const ITEM_MAKER: &str = "class ItemMaker
  def self.make(item_params)
    Item.new(item_params.merge(user_id: 3))
  end
end
";

// Permitted by another resource's controller, its factory keeps the submitted text for the check.
const SIZED_ITEM: &str = "class SizedItem < ApplicationRecord
  validates :size, numericality: true
  after_initialize { self.title ||= \"none\" }
end
";

// Its `new` takes no second argument.
const PLAIN_ITEM: &str = "class PlainItem < ApplicationRecord
  after_initialize { self.title ||= \"none\" }

  def self.new(attrs = {})
    super(attrs)
  end
end
";

// Nor does the `new` of the module it extends.
const MADE_ITEM: &str = "class MadeItem < ApplicationRecord
  extend MadeItemMaker
  after_initialize { self.title ||= \"none\" }
end
";

const MADE_ITEM_MAKER: &str = "module MadeItemMaker
  def new(attrs = {})
    super(attrs)
  end
end
";

// Only its writer is public.
const SEALED_ITEM: &str = "class SealedItem < ApplicationRecord
  belongs_to :user, optional: true
  include SealedKey
  after_initialize do
    raise ArgumentError, \"bad\" if title == \"Bad\"
    self.title = title.to_s + \"!\"
  end

  def owned_by?(user) = user_id == user.id
end
";

const SEALED_KEY: &str = "module SealedKey
  private

  def user_id
    super
  end
end
";

const CONTROLLER: &str = r##"class NotesController < ApplicationController
  def built = show(Note.new(note_params))

  def built_inline = show(Note.new(params.require(:note).permit(:title)))

  def created = show(Note.create(note_params))

  def created_bang = show(Note.create!(note_params))

  def loaded
    Note.create!(note_params)
    show(Note.last)
  end

  def tagged
    tag = Tag.new(tag_params)
    render plain: [tag.name, tag.code, tag.seen].inspect
  end

  def item_built
    @user = User.create!(name: "U")
    @item = @user.items.build(item_params)
    render plain: [@item.title, @item.label, @item.owner_writes].inspect
  end

  def item_created
    @user = User.create!(name: "U")
    @item = @user.items.create!(item_params)
    render plain: [@item.title, @item.label].inspect
  end

  def item_made = render(plain: ItemMaker.make(item_params).label)

  def item_greeted
    @user = User.create!(name: "U")
    @item = @user.greeted_items.build(item_params)
    render plain: @item.label
  end

  def item_kept
    @user = User.create!(name: "U")
    @item = @user.items.build(item_params)
    render plain: [@item.user_id == @user.id, @item.owner_writes].inspect
  end

  def sized
    item = SizedItem.new(sized_item_params)
    render plain: [item.title, item.valid?].inspect
  end

  def extended_new
    @item = MadeItem.new(made_item_params)
    render plain: @item.title
  end

  def sealed
    @user = User.create!(name: "U")
    @item = @user.sealed_items.build(sealed_item_params)
    render plain: [@item.title, @item.owned_by?(@user)].inspect
  end

  def sealed_raises
    @user = User.create!(name: "U")
    begin
      @item = @user.sealed_items.create!(sealed_item_params)
    rescue ArgumentError
      render plain: @item.nil?.to_s
    end
  end

  def own_new
    PlainItem.create!(plain_item_params)
    render plain: PlainItem.last.title
  end

  private

  def item_params
    params.require(:item).permit(:title)
  end

  def sized_item_params
    params.require(:sized_item).permit(:title, :size)
  end

  def made_item_params
    params.require(:made_item).permit(:title)
  end

  def sealed_item_params
    params.require(:sealed_item).permit(:title)
  end

  def plain_item_params
    params.require(:plain_item).permit(:title)
  end

  def note_params
    params.require(:note).permit(:title, :size, :state)
  end

  def tag_params
    params.require(:tag).permit(:name)
  end

  def show(note)
    render plain: [note.title, note.slug, note.state, note.size, note.runs].inspect
  end
end
"##;

/// The action, what is sent, and the answer.
const ANSWERS: &[(&str, &str, &str)] = &[
    ("built", "note[title]=Abc", r#"["Abc", "abc", "open", 5, 1]"#),
    ("built", "note[title]=Abc&note[size]=9&note[state]=x", r#"["Abc", "abc", "x", 9, 1]"#),
    ("built", "note[title]=Abc&note[size]=", r#"["Abc", "abc", "open", 5, 1]"#),
    ("built_inline", "note[title]=Abc", r#"["Abc", "abc", "open", 5, 1]"#),
    ("created", "note[title]=Abc&note[size]=9", r#"["Abc", "abc", "open", 9, 1]"#),
    ("created_bang", "note[title]=Abc", r#"["Abc", "abc", "open", 5, 1]"#),
    ("loaded", "note[title]=Abc", r#"["Abc", "abc", "open", 5, 1]"#),
    ("tagged", "tag[name]=Abc", r#"["Abc", "ABC", "name"]"#),
    ("item_built", "item[title]=Abc", r#"["Abc", "owned Abc", 1]"#),
    ("item_created", "item[title]=Abc", r#"["Abc", "owned Abc"]"#),
    ("item_greeted", "item[title]=Abc", "owned Abc by U"),
    ("item_kept", "item[title]=Moved", r#"[true, 2]"#),
    ("sized", "sized_item[size]=abc", r#"["none", false]"#),
    ("sized", "sized_item[size]=3", r#"["none", true]"#),
    ("item_made", "item[title]=Abc", "owned Abc"),
    ("extended_new", "made_item[title]=Abc", "Abc"),
    ("sealed", "sealed_item[title]=Abc", r#"["Abc!", true]"#),
    ("sealed_raises", "sealed_item[title]=Bad", "true"),
    ("own_new", "plain_item[title]=Abc", "Abc"),
];

fn app(verb: &str) -> emit_and_run::Overlay {
    let mut actions: Vec<&str> = ANSWERS.iter().map(|(action, ..)| *action).collect();
    actions.dedup();
    let routes: String = actions.iter().map(|action| format!("  {verb} \"/{action}\", to: \"notes#{action}\"\n")).collect();
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/note.rb", NOTE)
        .write("app/models/tag.rb", TAG)
        .write("app/models/user.rb", USER)
        .write("app/models/item.rb", ITEM)
        .write("app/models/item_maker.rb", ITEM_MAKER)
        .write("app/models/plain_item.rb", PLAIN_ITEM)
        .write("app/models/sized_item.rb", SIZED_ITEM)
        .write("app/models/made_item.rb", MADE_ITEM)
        .write("app/models/made_item_maker.rb", MADE_ITEM_MAKER)
        .write("app/models/sealed_item.rb", SEALED_ITEM)
        .write("app/models/sealed_key.rb", SEALED_KEY)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::API\nend\n")
        .write("app/controllers/notes_controller.rb", CONTROLLER)
        .write("config/routes.rb", &format!("Rails.application.routes.draw do\n{routes}end\n"))
}

fn probe() -> String {
    let mut probe = String::from(
        r##"
def post(path, body)
  env = { "REQUEST_METHOD" => "POST", "PATH_INFO" => path, "QUERY_STRING" => "", "CONTENT_TYPE" => "application/x-www-form-urlencoded", "CONTENT_LENGTH" => body.bytesize.to_s, "rack.input" => StringIO.new(body) }
  _status, _headers, out = Main.run_rack(env)
  text = +""
  out.each { |part| text << part }
  text
end
bad = []
"##,
    );
    for (action, sent, want) in ANSWERS {
        probe.push_str(&format!("got = post(\"/{action}\", \"{sent}\")\nbad << \"{action} {sent}: #{{got}}\" unless got == %q({want})\n"));
    }
    probe.push_str("raise bad.join(\"\\n\") unless bad.empty?\nputs \"ALL OK\"\n");
    probe
}

#[test]
fn the_callbacks_see_what_the_params_assigned() {
    app("post").run_ruby(&probe()).assert_passes();

    let paths: Vec<String> = ANSWERS.iter().map(|(action, ..)| format!("/{action}")).collect();
    let requests: Vec<(&str, &str)> = paths.iter().zip(ANSWERS).map(|(path, (_, sent, _))| (path.as_str(), *sent)).collect();
    // `GET`, as the Rails side takes a path and a query.
    let Some(given) = app("get").requests_under_rails(&[], "", &requests) else {
        return prerequisite::missing("after_initialize with params: Rails is not installed");
    };
    for ((action, sent, want), given) in ANSWERS.iter().zip(&given) {
        assert_eq!(*given, serde_json::json!([200, want]), "{action} {sent} under Rails");
    }
}

// A strict target lowers its controllers without the models.
#[test]
fn a_strict_target_runs_the_callbacks_after_the_owner() {
    let files = [
        ("db/schema.rb", SCHEMA),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n"),
        ("app/models/user.rb", "class User < ApplicationRecord\n  has_many :items\nend\n"),
        ("app/models/item.rb", "class Item < ApplicationRecord\n  belongs_to :user\n  after_initialize { self.label = title }\nend\n"),
        (
            "app/controllers/items_controller.rb",
            "class ItemsController < ActionController::Base
  def create
    @user = User.find(params[:user_id])
    @item = @user.items.create!(item_params)
    head :ok
  end

  private

  def item_params
    params.require(:item).permit(:title)
  end
end
",
        ),
        ("config/routes.rb", "Rails.application.routes.draw do\n  post \"/users/:user_id/items\", to: \"items#create\"\nend\n"),
    ];
    let tree = files.iter().map(|(path, text)| (std::path::PathBuf::from(path), text.as_bytes().to_vec())).collect();
    let mut app = roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest");
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let emitted = roundhouse::emit::typescript::emit(&app);
    let controller = &emitted.iter().find(|file| file.path.ends_with("items_controller.ts")).expect("the controller").content;
    let mut rest = controller.as_str();
    for step in ["Item.from_deferred_params(", "user_id", ".after_initialize()", "user_id !==", "this.item = ", ".save_bang()"] {
        let at = rest.find(step).unwrap_or_else(|| panic!("`{step}` is missing or too early in:\n{controller}"));
        rest = &rest[at + step.len()..];
    }

    // Elixir's callback answers a changed copy, which only the model takes: its factory runs it.
    let emitted = roundhouse::emit::elixir::emit(&app);
    let file = |name: &str| &emitted.iter().find(|file| file.path.ends_with(name)).expect(name).content;
    assert!(file("itemscontroller.ex").contains("Item.from_params("), "{}", file("itemscontroller.ex"));
    assert!(!file("itemscontroller.ex").contains("after_initialize("), "{}", file("itemscontroller.ex"));
    let factory = file("item.ex").split("def from_params(p) do").nth(1).and_then(|rest| rest.split("\n  end").next()).expect("the factory");
    assert!(factory.contains("instance = instance.__struct__.after_initialize(instance)"), "{factory}");
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn the_callbacks_see_what_the_params_assigned_on_spinel() {
    app("post")
        .run_spinel_with_db(
            r##"
def answer(action, params)
  c = NotesController.new
  c.params = params
  c.process_action(action)
  c.response_body
end
got = answer(:built, { "note" => { "title" => "Abc" } })
raise "built #{got}" unless got == %q(["Abc", "abc", "open", 5, 1])
got = answer(:loaded, { "note" => { "title" => "Abc", "size" => "9" } })
raise "loaded #{got}" unless got == %q(["Abc", "abc", "open", 9, 1])
got = answer(:item_built, { "item" => { "title" => "Abc" } })
raise "item_built #{got}" unless got == %q(["Abc", "owned Abc", 1])
puts "assigned"
"##,
        )
        .assert_passes();
}
