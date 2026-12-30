//! Exercise the same RBS + Ruby library path used for framework runtime files.
use roundhouse::rbs::{parse_app_ivars, parse_app_signatures, print_method_signature, print_ty};
use roundhouse::runtime_src::parse_library_with_rbs;
use roundhouse::{ClassId, Symbol, Ty};

#[path = "support/scratch.rs"]
mod scratch;

include!("support/rbs_generic_box.inc");

#[test]
fn scoped_class_parameters_survive_rbs() {
    let source = r#"
class Pair[A, B]
  @second: B
  def swap: () -> Pair[B, A]
  def nested: () -> Hash[String, Array[A]]
  def shadow: [A] (A other) -> A
end
"#;
    let id = ClassId(Symbol::from("Pair"));
    let methods = &parse_app_signatures(source).unwrap()[&id];
    let receiver = Ty::Class {
        id: id.clone(),
        args: vec![Ty::Int, Ty::Str].into(),
    };
    let sig = |name: &str| {
        print_method_signature(name, &methods[&Symbol::from(name)].subst_self(&receiver)).unwrap()
    };
    let ivars = parse_app_ivars(source).unwrap();
    let raw = Ty::Class {
        id: id.clone(),
        args: vec![].into(),
    };
    assert_eq!(
        ivars[&id][&Symbol::from("second")].subst_self(&raw),
        Ty::Untyped
    );
    assert_eq!(sig("swap"), "def swap: () -> Pair[String, Integer]");
    assert_eq!(
        sig("nested"),
        "def nested: () -> Hash[String, Array[Integer]]"
    );
    assert_eq!(sig("shadow"), "def shadow: (untyped other) -> untyped");
    assert_eq!(
        ivars[&id][&Symbol::from("second")].subst_self(&receiver),
        Ty::Str
    );
}

#[test]
fn lexical_class_receiver_and_generic_instance_share_a_library_body() {
    let source = br#"
module Catalog
  class Box
    def initialize(item); @item = item; end
    def self.label; "box"; end
    def label; Box.label; end
    def value; @item; end
  end
end
class Box
  def self.label; 42; end
end
"#;
    let sig = r#"
module Catalog
  class Box[T]
    def initialize: (T item) -> void
    def self.label: () -> String
    def label: () -> String
    def value: () -> T
  end
end
class Box
  def self.label: () -> Integer
end
"#;
    let classes = parse_library_with_rbs(source, sig, "catalog.rb").unwrap();
    let nested = classes
        .iter()
        .find(|c| c.name.0.as_str() == "Catalog::Box")
        .unwrap();
    let instance_body = |name| {
        let method = nested
            .methods()
            .find(|m| {
                m.receiver == roundhouse::dialect::MethodReceiver::Instance
                    && m.name.as_str() == name
            })
            .unwrap();
        method.body.ty.as_ref().unwrap()
    };
    assert_eq!(instance_body("label"), &Ty::Str);
    assert!(
        matches!(instance_body("value"), Ty::TypeParam { binder, .. } if binder.owner == nested.name)
    );
}

#[test]
fn constructor_infers_independent_arguments() {
    let classes = parse_library_with_rbs(SOURCE, SIG, "box.rb").unwrap();
    for method in classes[1].methods() {
        let expected = match method.name.as_str() {
            "number" => "Integer",
            "text" => "String",
            "labels" => "Array[String]",
            "mapping" => "Hash[String, String]",
            "optional_numbers" => "Array[Integer?]",
            "article" => "Article",
            "saved_nil" | "boxed_nil" => {
                assert_eq!(method.body.ty, Some(Ty::Bool));
                continue;
            }
            "nil_slot" | "past_end" | "optional_slot" | "optional_miss" => {
                assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), "Box[nil]");
                continue;
            }
            _ => unreachable!(),
        };
        let roundhouse::expr::ExprNode::Send {
            recv: Some(recv), ..
        } = method.body.node.as_ref()
        else {
            panic!("expected value read")
        };
        assert_eq!(
            print_ty(recv.ty.as_ref().unwrap()),
            format!("Box[{expected}]")
        );
        assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), expected);
    }
}

#[test]
fn application_sidecar_supplies_the_generic_library_and_model_call() {
    let dir = box_app("generic-sidecar");
    for sub in ["app/models", "db"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("db/schema.rb"), "ActiveRecord::Schema.define do\n  create_table :articles do |t|\n    t.string :title\n  end\nend\n").unwrap();
    std::fs::write(dir.join("app/models/article.rb"), "class Article < ActiveRecord::Base\n  def self.boxed\n    Box.new(42)\n  end\n  def self.boxed_number\n    Box.new(42).value\n  end\nend\n").unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let method = app
        .models
        .iter()
        .flat_map(|m| m.methods())
        .find(|m| m.name.as_str() == "boxed_number")
        .unwrap();
    assert_eq!(method.body.ty, Some(Ty::Int));
    use roundhouse::project::{BuildTarget, target_files};
    let ruby = target_files(&app, &dir, BuildTarget::Ruby).unwrap();
    let sidecar = |file: &str| {
        &ruby
            .iter()
            .find(|(name, _)| name.ends_with(file))
            .unwrap()
            .1
    };
    let declaration = sidecar("app/models/box.rbs");
    let caller = sidecar("app/models/article.rbs");
    assert!(
        declaration.lines().any(|l| l.trim() == "class Box"),
        "{declaration}"
    );
    assert!(
        caller.contains("def self.boxed:") && !caller.contains("Box["),
        "{caller}"
    );
    let models = roundhouse::emit::ruby::emit_lowered_models(&app);
    let standalone = &models
        .iter()
        .find(|f| f.path.ends_with("article.rbs"))
        .unwrap()
        .content;
    assert!(
        standalone.contains("def self.boxed:") && !standalone.contains("Box["),
        "{standalone}"
    );
    // Both TypeScript backends already emitted the unparameterized
    // class. Parsing its binder must preserve the gradual field type.
    for target in [BuildTarget::Typescript, BuildTarget::TypescriptWorker] {
        let (files, diagnostics) =
            roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let boxed = &files
            .iter()
            .find(|(name, _)| name.ends_with("app/models/box.ts"))
            .unwrap()
            .1;
        assert!(boxed.contains("value: any"), "{boxed}");
    }
}

#[test]
fn constructors_reserve_trailing_arguments_and_match_nullable_patterns() {
    for (signature, params, args) in [
        (
            "*String labels, T value",
            "*labels, value",
            "\"a\", \"b\", 42",
        ),
        ("?String label, T value", "label = nil, value", "42"),
        ("T? value", "value", "42"),
        (
            "?String label, T value, tag: Integer",
            "label = nil, value, tag:",
            "42, tag: 0",
        ),
        ("Hash[Symbol, T] value", "value", "{tag: 42}"),
        ("Array[T] value, T other", "value, other", "[], 42"),
        ("T value, Array[T] other", "value, other", "42, []"),
        ("Hash[String, T?] value, T other", "value, other", "{}, 42"),
        ("Array[Array[T]] value, T other", "value, other", "[[]], 42"),
        ("value: T", "value:", "value: 42"),
        ("?value: T", "value: nil", "value: 42"),
        ("**T value", "**value", "tag: 42"),
    ] {
        let source = format!(
            "class Holder\n def initialize({params})\n @value = value\n end\nend\nclass Use\n def self.run\n Holder.new({args})\n end\nend"
        );
        let sig = format!(
            "class Holder[T]\n def initialize: ({signature}) -> void\nend\nclass Use\n def self.run: () -> Holder[Integer]\nend"
        );
        let classes = parse_library_with_rbs(source.as_bytes(), &sig, "holder.rb").unwrap();
        assert_eq!(
            print_ty(classes[1].method_at(0).body.ty.as_ref().unwrap()),
            "Holder[Integer]",
            "{signature}"
        );
    }
}

#[test]
fn rest_bindings_preserve_agreement_and_erase_conflicts() {
    let classes = parse_library_with_rbs(
        b"class Same\n def initialize(*items); @items = items; end\nend\nclass Use\n def self.ok; Same.new(1,2); end\n def self.mixed; Same.new(1, \"x\"); end\nend",
        "class Same[T]\n def initialize: (*T items) -> void\nend\nclass Use\n def self.ok: () -> Same\n def self.mixed: () -> Same\nend",
        "rest.rb",
    ).unwrap();
    for method in classes[1].methods() {
        let expected = if method.name.as_str() == "ok" {
            "Same[Integer]"
        } else {
            "Same[untyped]"
        };
        assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), expected);
    }
}

#[test]
fn block_parameters_keep_the_constructed_receiver_arguments() {
    use roundhouse::expr::ExprNode;
    let classes = parse_library_with_rbs(
        br#"
class Holder
  def initialize(item)
    @item = item
  end
  def visit
    yield @item
  end
end
class Caller
  def self.probe
    Holder.new(42).visit { |item| item }
  end
end
"#,
        r#"
class Holder[T]
  def initialize: (T item) -> void
  def visit: () { (T) -> void } -> void
end
class Caller
  def self.probe: () -> void
end
"#,
        "visit.rb",
    )
    .unwrap();
    let ExprNode::Send {
        block: Some(block), ..
    } = &*classes[1].method_at(0).body.node
    else {
        panic!("expected visit block")
    };
    let ExprNode::Lambda { body, .. } = &*block.node else {
        panic!("expected lambda")
    };
    assert_eq!(body.ty, Some(Ty::Int));
}

#[test]
fn splats_do_not_bind_the_entire_array_as_one_argument() {
    for (param, signature) in [("value", "T value"), ("*items", "*T items")] {
        let src = format!(
            "class Holder\n def initialize({param})\n end\nend\nclass Use\n def self.run\n Holder.new(*[42])\n end\nend"
        );
        let sig = format!(
            "class Holder[T]\n def initialize: ({signature}) -> void\nend\nclass Use\n def self.run: () -> Holder\nend"
        );
        let classes = parse_library_with_rbs(src.as_bytes(), &sig, "splat.rb").unwrap();
        assert_eq!(
            print_ty(classes[1].method_at(0).body.ty.as_ref().unwrap()),
            "Holder",
            "{signature}"
        );
    }
}

#[test]
fn tuple_inference_skips_divergent_arms_and_preserves_range_slices() {
    let source = br#"
class Holder
  def initialize(item); @item=item; end
end
class Reader
  def self.keep(flag, pair); Holder.new(flag ? pair : raise("stop")); end
  def self.slice(pair, range); pair[range]; end
end
"#;
    let sig = r#"
class Holder[T]
  def initialize: ([T, String] item) -> void
end
class Reader
  def self.keep: (bool flag, [Integer, String] pair) -> untyped
  def self.slice: ([Integer, Integer] pair, Range[Integer] range) -> untyped
end
"#;
    let classes = parse_library_with_rbs(source, sig, "read.rb").unwrap();
    let result = |i: usize| print_ty(classes[1].method_at(i).body.ty.as_ref().unwrap());
    assert_eq!(result(0), "Holder[Integer]");
    assert_eq!(result(1), "Array[Integer]?");
}

#[test]
fn constructors_keep_class_values_and_tuple_components() {
    for (param, declaration, arg, expected) in [
        ("T", "", "Widget", "Class[Widget]"),
        ("[T, String]", "[Integer, String] pair", "pair", "Integer"),
        ("[T, String]", "", r#"[42, "x"]"#, "Integer"),
        ("[Integer, T]", "", r#"[42, "x"]"#, "String"),
        ("[T, String]?", "", r#"[42, "x"]"#, "Integer"),
        ("[String, [T, Integer]]", "", r#"["x", [true, 42]]"#, "bool"),
        ("Array[[T, String]]", "([Integer, String] | [String, String]) pair", r#"[[42, "a"], pair]"#, "untyped"),
        ("Array[[T, String]]", "([Integer, String] | [Integer, bool]) pair", r#"[[42, "a"], pair]"#, "Integer"),
        ("Array[[T, String]]", "[String, String] pair", r#"[pair, [42, "a"]]"#, "untyped"),
        ("Array[[T, String]]", "[Integer, String] pair", r#"[pair, [42, "a"]]"#, "Integer"),
        ("Hash[String, [T, String]]", "[String, String] pair", r#"{"p"=>pair, "x"=>[42,"a"]}"#, "untyped"),
        ("Array[[T, String]]", "", r#"[[42, "a"], [7, "b"]]"#, "Integer"),
        ("Hash[String, [T, String]]", "", r#"{"x"=>[42,"a"]}"#, "Integer"),
        ("[T, String]", "", "[42]", "untyped"),
        ("[T, T]", "", r#"[42, "x"]"#, "untyped"),
        (
            "{ value: T, name: String }",
            "{ name: String, value: Integer } pair",
            "pair",
            "Integer",
        ),
    ] {
        let args = if declaration.is_empty() { "" } else { "pair" };
        let ruby = format!(
            "class Holder\n def initialize(item)\n end\nend\nclass Use\n def self.run({args})\n Holder.new({arg})\n end\nend"
        );
        let rbs = format!(
            "class Holder[T]\n def initialize: ({param} item) -> void\nend\nclass Use\n def self.run: ({declaration}) -> Holder\nend"
        );
        let classes = parse_library_with_rbs(ruby.as_bytes(), &rbs, "argument.rb").unwrap();
        assert_eq!(
            print_ty(classes[1].method_at(0).body.ty.as_ref().unwrap()),
            format!("Holder[{expected}]")
        );
    }
}

#[test]
fn inherited_factories_keep_the_receiver_and_class_storage_is_nilable() {
    let source = br#"
class Box
  def initialize(item)
    @memo = item
  end
  def memo
    @memo
  end
  def self.set
    @memo = "x"
  end
  def self.read
    @memo
  end
  def self.make
    new(42)
  end
end
class Child < Box
  def child_only
    7
  end
end
class Use
  def self.run
    Child.make.child_only
  end
  def self.inherited_memo
    Child.make.memo
  end
end
"#;
    let sig = r#"
class Box[T]
  @memo: T
  def initialize: (T item) -> void
  def memo: () -> T
  def self.set: () -> String
  def self.read: () -> String?
  def self.make: () -> instance
end
class Child < Box[Integer]
  def child_only: () -> Integer
end
class Use
  def self.run: () -> Integer
  def self.inherited_memo: () -> untyped
end
"#;
    let classes = parse_library_with_rbs(source, sig, "factory.rb").unwrap();
    let body = |name: &str| {
        classes[0]
            .methods()
            .find(|m| m.name.as_str() == name)
            .unwrap()
            .body
            .ty
            .as_ref()
            .unwrap()
    };
    assert_eq!(body("make"), &Ty::SelfInstance);
    assert_eq!(print_ty(body("read")), "String?");
    assert_eq!(classes[2].method_at(0).body.ty, Some(Ty::Int));
    assert_eq!(classes[2].method_at(1).body.ty, Some(Ty::Untyped));
}

#[test]
fn receiver_sides_with_the_same_name_retain_their_own_signatures() {
    let source = b"class Box\n def value\n @value\n end\n def self.value\n 1\n end\nend";
    let sig = "class Box[T]\n def value: () -> T\n def self.value: () -> Integer\nend";
    let dir = box_app("receiver-sides");
    std::fs::write(dir.join("lib/box.rb"), source).unwrap();
    std::fs::write(dir.join("sig/box.rbs"), sig).unwrap();
    let app = roundhouse::ingest::ingest_app(&dir).unwrap();
    let signature = &app.rbs_signatures[&ClassId("Box".into())][&Symbol::from("value")];
    assert!(matches!(signature, Ty::Fn(sig) if matches!(sig.ret.as_ref(), Ty::TypeParam { .. })));
    let classes = parse_library_with_rbs(source, sig, "box.rb").unwrap();
    let class = &classes[0];
    assert!(
        matches!(&class.method_at(0).signature, Some(Ty::Fn(sig)) if matches!(sig.ret.as_ref(), Ty::TypeParam { .. }))
    );
    assert!(matches!(&class.method_at(1).signature, Some(Ty::Fn(sig)) if *sig.ret == Ty::Int));
}

#[test]
fn parameterized_class_objects_are_distinct_from_instances() {
    let classes = parse_library_with_rbs(
        b"class Box\n def initialize(x); @x=x; end\nend\nclass Use\n def self.run; Box.new(Box.new(42).class); end\nend",
        "class Box[T]\n def initialize: (T x) -> void\nend\nclass Use\n def self.run: () -> Box\nend",
        "class_object.rb",
    ).unwrap();
    assert_eq!(print_ty(classes[1].method_at(0).body.ty.as_ref().unwrap()), "Box[Class[Box[Integer]]]");
    let overridden = parse_library_with_rbs(
        b"class Box\n def initialize(x); @x=x; end\n def class; self; end\nend\nclass Use\n def self.run; Box.new(Box.new(42).class); end\nend",
        "class Box[T]\n def initialize: (T x) -> void\n def class: () -> Box[T]\nend\nclass Use\n def self.run: () -> Box\nend",
        "overridden_class.rb",
    ).unwrap();
    assert_eq!(print_ty(overridden[1].method_at(0).body.ty.as_ref().unwrap()), "Box[Box[Integer]]");
}

include!("support/rbs_generic_analysis_review.inc");
