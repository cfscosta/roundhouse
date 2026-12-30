//! Source-gem sidecars preserve separate generic instance and singleton contracts.
#[path = "support/scratch.rs"]
mod scratch;

use roundhouse::Ty;
use roundhouse::dialect::MethodReceiver;

fn assert_item_signatures(app: &roundhouse::App, instance: Ty, singleton: Ty) {
    let receiver = Ty::Class {
        id: roundhouse::ClassId("Box".into()),
        args: vec![Ty::Bool].into(),
    };
    for (side, expected) in [
        (MethodReceiver::Instance, instance),
        (MethodReceiver::Class, singleton),
    ] {
        let method = app
            .library_classes
            .iter()
            .filter(|class| class.name.0.as_str() == "Box")
            .flat_map(|class| class.methods())
            .find(|method| method.receiver == side && method.name.as_str() == "item")
            .unwrap();
        let Some(Ty::Fn(sig)) = &method.signature else {
            panic!("missing {side:?} signature");
        };
        let actual = if side == MethodReceiver::Instance {
            sig.ret.subst_self(&receiver)
        } else {
            (*sig.ret).clone()
        };
        assert_eq!(actual, expected, "{side:?}");
    }
}

fn install_source_gem(dir: &std::path::Path, ruby: &str, rbs: &str) {
    let write = |path: &str, content: &str| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    };
    write("Gemfile", "source 'https://rubygems.org'\ngem 'rubyish'\n");
    write(
        "Gemfile.lock",
        "GEM\n  remote: https://rubygems.org/\n  specs:\n    rubyish (0.1.0)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  rubyish\n",
    );
    write(".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n");
    write("roundhouse.yml", "extensions:\n  - config/roundhouse\n");
    write(
        "config/roundhouse/gems.yml",
        "source_gems:\n  - {gem: \"rubyish\"}\n",
    );
    write("config/application.rb", "Bundler.require(*Rails.groups)\n");
    let gem = "vendor/bundle/ruby/3.4.0/gems/rubyish-0.1.0";
    write(
        &format!("{gem}/rubyish.gemspec"),
        "Gem::Specification.new do |s|\n s.name = 'rubyish'\n s.version = '0.1.0'\n s.summary = 'x'\n s.authors = ['roundhouse']\n s.files = Dir['lib/**/*.rb']\nend\n",
    );
    write(
        &format!("{gem}/lib/rubyish.rb"),
        ruby,
    );
    write(
        &format!("{gem}/sig/box.rbs"),
        rbs,
    );
}

#[test]
fn source_gem_singleton_signature_and_app_precedence() {
    let plain = "class Box\n def self.item: () -> Integer\nend\n";
    let generic = "class Box[T]\n def self.item: () -> String\nend\n";
    let both = "class Box[T]\n def item: () -> Array[T]\n def self.item: () -> String\nend\n";
    let reader = "class Box[T]\n def item: () -> Array[T]\nend\n";
    let combined = format!("{reader}{plain}");
    let reversed = format!("{plain}{reader}");
    for (first, second, instance, singleton) in [
        ("", "", Ty::Bool, Ty::Str),
        (plain, "", Ty::Bool, Ty::Int),
        ("class Box[T]\n def item: () -> T\nend\n", "", Ty::Bool, Ty::Str),
        ("class Box[T]\n def self.item: () -> Integer\nend\n", "", Ty::Bool, Ty::Int),
        (
            "class Box[T]\n def item: () -> T\n def self.item: () -> Integer\nend\n",
            "",
            Ty::Bool,
            Ty::Int,
        ),
        (both, "", Ty::Array { elem: Ty::Bool.into() }, Ty::Str),
        // Last app declaration wins on its own side only, in either file order.
        (plain, generic, Ty::Bool, Ty::Str),
        (generic, plain, Ty::Bool, Ty::Int),
        (plain, both, Ty::Array { elem: Ty::Bool.into() }, Ty::Str),
        (both, plain, Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
        (both, generic, Ty::Array { elem: Ty::Bool.into() }, Ty::Str),
        (reader, plain, Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
        (plain, reader, Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
        (combined.as_str(), "", Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
        (reversed.as_str(), "", Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
    ] {
        let dir = scratch::dir("source-gem-generic");
        install_source_gem(
            &dir,
            "class Box\n def item; @item; end\n def self.item; 'ok'; end\nend\n",
            "class Box[T]\n def item: () -> T\n def self.item: () -> String\nend\n",
        );
        std::fs::create_dir_all(dir.join("sig")).unwrap();
        for (path, declarations) in [("sig/box.rbs", first), ("sig/second.rbs", second)] {
            if !declarations.is_empty() {
                std::fs::write(dir.join(path), declarations).unwrap();
            }
        }
        let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
        roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
        assert_item_signatures(&app, instance, singleton);
    }
}

#[test]
fn plain_reopenings_update_an_attached_class_only_signature() {
    let generic = "class Box[T]\n def self.item: () -> String\nend\n";
    let plain = "class Box\n def self.item: () -> Integer\nend\n";
    let combined = format!("{generic}{plain}");
    let reversed = format!("{plain}{generic}");
    for (first, second, expected) in [
        (generic, plain, Ty::Int),
        (plain, generic, Ty::Str),
        (combined.as_str(), "", Ty::Int),
        (reversed.as_str(), "", Ty::Str),
    ] {
        let dir = scratch::dir("singleton-reopen");
        for (path, content) in [
            ("lib/box.rb", "class Box\n def self.item; 1; end\nend\n"),
            ("sig/box.rbs", first),
            ("sig/second.rbs", second),
        ] {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let app = roundhouse::ingest::ingest_app(&dir).unwrap();
        let class = app.library_classes.iter().find(|c| c.name.0.as_str() == "Box").unwrap();
        let method = class.methods().find(|m| m.name.as_str() == "item").unwrap();
        let declared = &app.rbs_signatures[&class.name][&method.name];
        assert_eq!(method.signature.as_ref(), Some(declared));
        let Ty::Fn(sig) = declared else { panic!("missing singleton signature") };
        assert_eq!(*sig.ret, expected);
    }
}

/// A single app is enough to observe both the class signature stamped on
/// the library and the result of dispatch from a model. Check them separately.
fn receiver_app(ruby: &str, app_sigs: &[&str], gem: Option<&str>, call: &str) -> roundhouse::App {
    let dir = scratch::dir("receiver-matrix");
    let write = |path: &str, text: &str| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    if let Some(sig) = gem {
        install_source_gem(&dir, ruby, sig);
    } else {
        write("lib/box.rb", ruby);
    }
    for (i, sig) in app_sigs.iter().enumerate() {
        if !sig.is_empty() {
            write(&format!("sig/{i}.rbs"), sig);
        }
    }
    write(
        "db/schema.rb",
        "ActiveRecord::Schema.define do\n create_table :articles do |t|\n t.string :title\n end\nend\n",
    );
    write(
        "app/models/article.rb",
        &format!("class Article < ActiveRecord::Base\n def self.probe; {call}; end\nend\n"),
    );
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    app
}

fn result(app: &roundhouse::App, owner: &str, name: &str, side: MethodReceiver) -> Ty {
    let method = app
        .library_classes
        .iter()
        .filter(|class| class.name.0.as_str() == owner)
        .flat_map(|class| class.methods())
        .find(|m| m.name.as_str() == name && m.receiver == side)
        .unwrap_or_else(|| panic!("missing {owner} {side:?} {name}"));
    let Some(Ty::Fn(sig)) = &method.signature else { panic!("missing signature for {owner} {side:?} {name}") };
    (*sig.ret).clone()
}

fn probe(app: &roundhouse::App) -> &Ty {
    app.models
        .iter()
        .flat_map(|model| model.methods())
        .find(|m| m.name.as_str() == "probe")
        .unwrap()
        .body
        .ty
        .as_ref()
        .unwrap()
}

#[test]
fn inline_class_method_does_not_replace_the_gems_generic_reader() {
    let gem = "class Box[T]\n def initialize: (T v) -> void\n def item: () -> T\n def self.item: () -> String\nend\n";
    for separate in [false, true] {
        let dir = scratch::dir("mixed-inline");
        install_source_gem(&dir, "module Rubyish\nend\n", gem);
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        let reader = "class Box\n def initialize(v); @v = v; end\n def item; @v; end\n";
        let singleton = " extend T::Sig\n sig { returns(Integer) }\n def self.item; 42; end\nend\n";
        if separate {
            std::fs::write(dir.join("lib/box.rb"), format!("{reader}end\n")).unwrap();
            std::fs::write(dir.join("lib/factory.rb"), format!("class Box\n{singleton}")).unwrap();
        } else {
            std::fs::write(dir.join("lib/box.rb"), format!("{reader}{singleton}")).unwrap();
        }
        let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
        roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
        assert!(matches!(result(&app, "Box", "item", MethodReceiver::Instance), Ty::TypeParam { .. }));
        assert_eq!(result(&app, "Box", "item", MethodReceiver::Class), Ty::Int);
    }
}

#[test]
fn an_inline_override_keeps_source_receiver_and_gradual_relation_rules() {
    for (receiver, annotation, expected) in [
        (MethodReceiver::Instance, "Integer", Ty::Int),
        (MethodReceiver::Class, "ActiveRecord::Relation", Ty::Untyped),
        (MethodReceiver::Class, "ActiveRecord::AssociationRelation", Ty::Untyped),
        (MethodReceiver::Class, "ActiveRecord::Associations::CollectionProxy", Ty::Untyped),
    ] {
        let dir = scratch::dir("inline-override");
        let (methods, default) = if receiver == MethodReceiver::Instance {
            ("def item; 42; end\n def self.item; 'ok'; end", "")
        } else {
            ("def self.item; nil; end\n def item; @v; end", " def self.item: () -> String\n")
        };
        let gem = format!("class Box[T]\n def initialize: (T v) -> void\n def item: () -> T\n{default}end\n");
        install_source_gem(&dir, "module Rubyish\nend\n", &gem);
        let ruby = format!(
            "class Box\n extend T::Sig\n def initialize(v); @v = v; end\n sig {{ returns({annotation}) }}\n {methods}\nend\n"
        );
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        std::fs::write(dir.join("lib/box.rb"), ruby).unwrap();
        let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
        roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
        assert_eq!(result(&app, "Box", "item", receiver), expected, "{annotation}");
    }
}

#[test]
fn overriding_one_field_keeps_the_other_gem_defaults() {
    let ruby = "class Bag\n def initialize(v); @items=[]; @backup=[v]; end\n def backup; @backup; end\nend\n";
    let gem = "class Bag[T]\n @items: Array[T]\n @backup: Array[T]\n def initialize: (T v) -> void\n def backup: () -> Array[T]\nend\n";
    let app = receiver_app(ruby, &["class Bag\n @items: Array[String]\nend\n"], Some(gem), "Bag.new(42).backup");
    let fields = &app.rbs_generic_ivars[&roundhouse::ClassId("Bag".into())];
    for (name, expected) in [("items", "Array[String]"), ("backup", "Array[T]")] {
        assert_eq!(roundhouse::rbs::print_ty(&fields[&roundhouse::Symbol::from(name)]), expected);
    }
    assert_eq!(roundhouse::rbs::print_ty(probe(&app)), "Array[Integer]");
}

#[test]
fn concrete_fields_follow_app_order_and_override_gem_defaults() {
    let plain = "class Bag\n @items: Array[String]\nend\n";
    let typed = "class Bag[T]\n @items: Array[T]\nend\n";
    let class_field = "class Bag\n self.@items: Array[Float]\nend\n";
    let gem = "class Bag[T]\n @items: Array[T]\n def value: () -> T\nend\n";
    let ruby = "class Bag\n def initialize(value); @value=value; @items=[]; end\n def value; @value; end\nend\n";
    // A binder on Bag must not make an unrelated class resolve fields.
    let unrelated = "class Plain\n @name: external_alias\nend\n";
    let alias = "type external_alias = String\n";
    let both = format!("{typed}{plain}");
    let reversed = format!("{plain}{typed}");
    for (sigs, default, expected) in [
        (vec![plain], Some(gem), "Array[String]"),
        (vec![unrelated, plain, alias], Some(gem), "Array[String]"),
        (vec![typed, plain], None, "Array[String]"),
        (vec![plain, typed], None, "Array[T]"),
        (vec![both.as_str()], None, "Array[String]"),
        (vec![reversed.as_str()], None, "Array[T]"),
        (vec![typed], Some(plain), "Array[T]"),
        (vec![class_field], Some(gem), "Array[T]"),
        (vec![plain], None, ""),
    ] {
        let app = receiver_app(ruby, &sigs, default, "Bag.new(42).value");
        let field = app
            .rbs_generic_ivars
            .get(&roundhouse::ClassId("Bag".into()))
            .and_then(|fields| fields.get(&roundhouse::Symbol::from("items")));
        assert_eq!(field.map(roundhouse::rbs::print_ty).unwrap_or_default(), expected, "{sigs:?} {default:?}");
    }
}

#[test]
fn active_facade_wins_over_singletons_from_app_and_gem() {
    for active in [true, false] {
        let constants = if active { "" } else { " COMMON = Commonmarker\n PARSER = Nokogiri\n" };
        let ruby = format!("class Markdowner\n{constants} def self.to_raw(text); 42; end\nend\n");
        let instance = "def to_raw: (untyped text) -> Integer";
        let singleton = "def self.to_raw: (untyped text) -> Integer";
        for methods in [format!("{instance}\n {singleton}"), singleton.into(), instance.into()] {
            let sig = format!("class Markdowner[T]\n {methods}\nend\n");
            for from_gem in [false, true] {
                let app = if from_gem {
                    receiver_app(&ruby, &[], Some(&sig), "Markdowner.to_raw('x')")
                } else {
                    receiver_app(&ruby, &[&sig], None, "Markdowner.to_raw('x')")
                };
                let expected = if active { Ty::Str } else { Ty::Int };
                assert_eq!(
                    result(&app, "Markdowner", "to_raw", MethodReceiver::Class),
                    expected,
                    "{active} {from_gem} {sig}"
                );
                let shared = &app.rbs_signatures[&roundhouse::ClassId("Markdowner".into())]
                    [&roundhouse::Symbol::from("to_raw")];
                assert!(matches!(shared, Ty::Fn(f) if *f.ret == expected), "{shared:?}");
            }
        }
    }
}

#[test]
fn validate_every_singleton_after_keyword_alignment() {
    for (ruby_params, arguments, valid, invalid) in [
        ("x", "42", "Integer value", ""),
        ("x = 0", "42", "?Integer x", "Integer x"),
        ("*args", "42", "*Integer args", "Integer x"),
        ("*rest, x", "42", "*Integer rest, Integer x", "*Integer rest"),
        ("x:", "x: 42", "x: Integer", "y: Integer"),
        ("x: 0", "x: 42", "?x: Integer", "x: Integer"),
        ("**opts", "x: 42", "**Integer opts", "x: Integer"),
        ("x: 0", "x: 42", "?x: Integer", "?Integer x"),
        ("**opts", "x: 42", "**Integer opts", "?Integer opts"),
        ("x: 0, **opts", "x: 42", "?x: Integer, **Integer opts", "?Integer x, ?Integer opts"),
        ("x: 0, y: 1", "x: 42", "?y: Integer, ?x: Integer", "?x: Integer, ?z: Integer"),
        ("y: 0, x:", "x: 42", "x: Integer, ?y: Integer", "x: Integer, ?z: Integer"),
        ("x, y:", "42, y: 1", "Integer x, y: Integer", "x: Integer, y: Integer"),
    ] {
        for origin in ["class only", "local", "lifted"] {
            let mut ruby = String::from("class Box\n");
            let mut reader = "";
            if origin != "class only" {
                ruby.push_str(" def item; 1.0; end\n");
                reader = "def item: () -> Float\n ";
            }
            if origin == "lifted" {
                ruby.push_str(&format!(
                    "end\nmodule Hooks\n Box.instance_eval {{ def item({ruby_params}); 42; end }}\nend\n"
                ));
            } else {
                ruby.push_str(&format!(" def self.item({ruby_params}); 42; end\nend\n"));
            }
            // The body alone yields Integer. A valid declaration widens it,
            // so ignoring all declarations cannot satisfy both assertions.
            for (args, ret, expected) in [(valid, "Integer?", "Integer?"), (invalid, "String", "Integer")] {
                let sig = format!("class Box[T]\n {reader}def self.item: ({args}) -> {ret}\nend\n");
                let app = receiver_app(&ruby, &[&sig], None, &format!("Box.item({arguments})"));
                let class = result(&app, "Box", "item", MethodReceiver::Class);
                assert_eq!(roundhouse::rbs::print_ty(&class), expected, "{ruby}{sig}");
                assert_eq!(probe(&app), &class, "{ruby}{sig}");
                if !reader.is_empty() {
                    assert_eq!(result(&app, "Box", "item", MethodReceiver::Instance), Ty::Float, "{ruby}{sig}");
                }
            }
        }
    }
}

#[test]
fn a_block_is_not_a_positional_parameter() {
    for (args, expected) in [("?y: Integer, ?x: Integer", "Integer?"), ("x: Integer, ?y: Integer", "Integer")] {
        let ruby = "class Box\n def self.item(x: 0, y: 1, &blk); 42; end\nend\n";
        let sig = format!("class Box[T]\n def self.item: ({args}) {{ () -> Integer }} -> Integer?\nend\n");
        let app = receiver_app(ruby, &[&sig], None, "Box.item(x: 1) { 42 }");
        assert_eq!(roundhouse::rbs::print_ty(probe(&app)), expected);
    }
    for params in ["x", "x, &block"] {
        let ruby = format!("class Box\n def self.item({params}); 42; end\nend\n");
        for (args, ret, expected) in [("Integer x", "Integer?", "Integer?"), ("", "String", "Integer")] {
            let sig = format!("class Box[T]\n def self.item: ({args}) {{ () -> Integer }} -> {ret}\nend\n");
            let app = receiver_app(&ruby, &[&sig], None, "Box.item(42) { 1 }");
            let class = result(&app, "Box", "item", MethodReceiver::Class);
            assert_eq!(roundhouse::rbs::print_ty(&class), expected, "{ruby}{sig}");
            assert_eq!(probe(&app), &class, "{ruby}{sig}");
        }
    }
}

#[test]
fn late_openings_bind_class_and_instance_methods_independently() {
    let reader = "class Box[T]\n def initialize: (T x) -> void\n def item: () -> T\nend\n";
    // The body alone yields String. Only the declaration adds nil.
    let class_item = "class Box[T]\n def self.item: () -> String?\nend\n";
    let plain = "class Box\n def self.item: () -> String?\nend\n";
    let nullable_string = Ty::Union { variants: vec![Ty::Str, Ty::Nil].into() };
    let both = format!("{reader}{class_item}");
    let reversed = format!("{class_item}{reader}");
    for eval in ["instance_eval", "class_eval", "module_eval", "class_exec", "module_exec"] {
        let receiver = if eval == "instance_eval" { "" } else { "self." };
        let ruby = format!(
            "class Box\n def initialize(x); @item=x; end\n def item; @item; end\nend\nmodule Hooks\n Box.{eval} {{ def {receiver}item; 'ok'; end }}\nend\n"
        );
        for (sigs, gem) in [
            (vec![both.as_str()], None),
            (vec![reversed.as_str()], None),
            (vec![reader, class_item], None),
            (vec![class_item, reader], None),
            (vec![], Some(both.as_str())),
            (vec![plain], Some(both.as_str())),
        ] {
            let app = receiver_app(&ruby, &sigs, gem, "Box.item");
            assert_eq!(probe(&app), &nullable_string, "{eval} {sigs:?}");
            assert_item_signatures(&app, Ty::Bool, nullable_string.clone());
        }
    }
}

#[test]
fn a_singleton_contract_cannot_retype_an_undeclared_instance() {
    let reader = "class Box[T]\n def item: () -> Float\nend\n";
    let singleton = "class Box[T]\n def self.item: () -> Integer\nend\n";
    for class_body in ["", " def self.item; 42; end\n"] {
        let ruby = format!("class Box\n def item; 1.0; end\n{class_body}end\n");
        for sigs in [vec![reader], vec![singleton], vec![reader, singleton], vec![singleton, reader]] {
            let app = receiver_app(&ruby, &sigs, None, "Box.new.item");
            assert_eq!(result(&app, "Box", "item", MethodReceiver::Instance), Ty::Float, "{ruby}{sigs:?}");
            if !class_body.is_empty() {
                assert_eq!(result(&app, "Box", "item", MethodReceiver::Class), Ty::Int, "{ruby}{sigs:?}");
            }
        }
    }
}

fn analyze_inherited_reader(singleton: &str, first: &str, second: &str, call: &str, gem: bool) -> (Ty, Ty) {
    let reader = if first.contains("item: (Integer)") || second.contains("item: (Integer)") {
        "def item(x); 1.0; end"
    } else {
        "def item; 42; end"
    };
    let ruby = format!("class Parent\n {reader}\nend\nclass Box < Parent\n {singleton}\nend\n");
    let default = gem.then_some("class Box[T] < Parent\n def item: () -> T\n def self.item: () -> Float\nend\n");
    let app = receiver_app(&ruby, &[first, second], default, call);
    if first.contains("Box[T]") || second.contains("Box[T]") || gem {
        assert_eq!(
            app.rbs_instance_methods[&roundhouse::ClassId("Box".into())].get(&roundhouse::Symbol::from("item")),
            Some(&None),
            "{first}{second}"
        );
    }
    (probe(&app).clone(), result(&app, "Box", "item", MethodReceiver::Class))
}

#[test]
fn explicit_inherited_instance_signature_survives_a_same_named_singleton() {
    let reader = "def item: () -> Integer";
    let class_item = "def self.item: () -> String";
    let declare = |body: &str| format!("class Box[T] < Parent\n {body}\nend\n");
    for (first, last) in [(reader, class_item), (class_item, reader)] {
        for (one, two) in [
            (declare(&format!("{first}\n {last}")), String::new()),
            (declare(first), declare(last)),
            (declare(first), format!("class Box\n {last}\nend\n")),
        ] {
            let actual = analyze_inherited_reader(
                "def self.item; 'ok'; end",
                &one,
                &two,
                "Box.new.item",
                false,
            );
            assert_eq!(actual, (Ty::Int, Ty::Str), "{one}{two}");
        }
    }
}

#[test]
fn plain_app_declarations_win_when_the_gem_supplies_the_binder() {
    let reader = "class Box < Parent\n def item: () -> Integer\nend\n";
    let class_item = "class Box < Parent\n def self.item: () -> String\nend\n";
    let both = "class Box < Parent\n def item: () -> Integer\n def self.item: () -> String\nend\n";
    for (first, last) in [(both, ""), (reader, class_item), (class_item, reader)] {
        let actual = analyze_inherited_reader(
            "def self.item; 'ok'; end",
            first,
            last,
            "Box.new.item",
            true,
        );
        assert_eq!(actual, (Ty::Int, Ty::Str), "{first}{last}");
    }
}

#[test]
fn ordinary_singletons_still_validate_the_declared_parameters() {
    for methods in [
        "def self.item: () -> String",
        "def item: () -> Float\n def self.item: () -> String",
        "def item: () -> Float\n def self.item: (x: Integer) -> String",
    ] {
        let sig = format!("class Box < Parent\n {methods}\nend\n");
        let actual =
            analyze_inherited_reader("def self.item(x); x; end", &sig, "", "Box.item(42)", false);
        assert_eq!(actual, (Ty::Int, Ty::Int), "{sig}");
    }
    for reader in [
        "class Box[T] < Parent\n def item: () -> Integer\nend\n",
        "class Box[T] < Parent\n def item: (Integer) -> Float\nend\n",
    ] {
        for params in ["()", "(x: Integer)"] {
            let class_item = format!("class Box\n def self.item: {params} -> String\nend\n");
            let together = format!("{reader}{class_item}");
            for (first, last) in [(reader, class_item.as_str()), (class_item.as_str(), reader), (&together, "")] {
                let actual = analyze_inherited_reader(
                    "def self.item(x); x; end",
                    first,
                    last,
                    "Box.item(42)",
                    false,
                );
                assert_eq!(actual, (Ty::Int, Ty::Int), "{first}{last}");
            }
        }
    }
}

#[test]
fn same_named_receivers_keep_their_signatures_across_class_openings() {
    let dir = scratch::dir("generic-reopen");
    for (path, content) in [
        (
            "lib/box.rb",
            "class Box\n def item; @item; end\nend\nclass Box\n def self.item; 'ok'; end\nend\n",
        ),
        (
            "sig/box.rbs",
            "class Box[T]\n def item: () -> T\n def self.item: () -> String\nend\n",
        ),
    ] {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    assert_item_signatures(&app, Ty::Bool, Ty::Str);
}

#[test]
fn runtime_ivars_keep_their_receiver_and_container_shape() {
    let classes = roundhouse::runtime_src::parse_library_with_rbs(
        b"class Slot\n def initialize; @labels = 1; end\n def labels; @labels; end\n def self.labels; @labels; end\n def identity(x); x; end\nend",
        "class Slot[T]\n @labels: Integer\n self.@labels: Array[String]\n def initialize: () -> void\n def labels: () -> Integer\n def self.labels: () -> Array[String]?\n def identity: (T x) -> T\nend",
        "slot.rb",
    ).unwrap();
    let method = |receiver| {
        classes[0]
            .methods()
            .find(|m| m.name.as_str() == "labels" && m.receiver == receiver)
            .unwrap()
    };
    let instance = method(MethodReceiver::Instance).body.ty.as_ref().unwrap();
    let singleton = method(MethodReceiver::Class).body.ty.as_ref().unwrap();
    assert!(
        instance == &Ty::Int
            || matches!(instance, Ty::Union { variants } if variants.contains(&Ty::Int) && variants.contains(&Ty::Nil) && variants.len() == 2),
        "{instance:?}"
    );
    assert!(
        matches!(singleton, Ty::Union { variants } if variants.len() == 2
            && variants.contains(&Ty::Nil)
            && variants.iter().any(|t| matches!(t, Ty::Array { elem } if **elem == Ty::Str))),
        "{singleton:?}"
    );
}

#[test]
fn unbound_ivar_parameters_preserve_container_shape() {
    let classes = roundhouse::runtime_src::parse_library_with_rbs(
        b"class Slot\n def initialize; @cache = {}; end\n def cache; @cache; end\nend",
        "class Slot[T]\n @cache: Hash[Integer, T]\n def initialize: () -> void\n def cache: () -> untyped\nend",
        "slot.rb",
    ).unwrap();
    let init = classes[0]
        .methods()
        .find(|m| m.name.as_str() == "initialize")
        .unwrap();
    let mut found = false;
    fn inspect(e: &roundhouse::Expr, found: &mut bool) {
        if let roundhouse::expr::ExprNode::Assign { value, .. } = &*e.node {
            *found |= matches!(&value.ty, Some(Ty::Hash { key, value }) if **key == Ty::Int && **value == Ty::Untyped);
        }
        e.node.for_each_child(&mut |child| inspect(child, found));
    }
    inspect(&init.body, &mut found);
    assert!(found, "{:?}", init.body);
}

#[test]
fn app_generic_ivar_declaration_is_retained_for_lowering() {
    let dir = scratch::dir("app-generic-ivars");
    for (path, content) in [
        (
            "lib/bag.rb",
            "class Bag\n def initialize; @items = []; end\n def items; @items; end\nend\n",
        ),
        (
            "sig/bag.rbs",
            "class Bag[T]\n @items: Array[T]\n def initialize: () -> void\n def items: () -> Array[T]\nend\n",
        ),
    ] {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let fields = &app.rbs_generic_ivars[&roundhouse::ClassId("Bag".into())];
    assert!(
        matches!(&fields[&roundhouse::Symbol::from("items")], Ty::Array { elem } if matches!(&**elem, Ty::TypeParam { .. }))
    );
}

#[test]
fn dual_rbs_declarations_survive_app_and_gem_ingest() {
    let ruby = r#"
class Box
  def initialize(x); @x = x; end
  def value; @x; end
  def shout_instance(x); x.upcase; end
  def self.shout(x); x.upcase; end
  def self.control(x); x.upcase; end
  def item; "a"; end
  def self.item; "b"; end
  def self.number; 42; end
end
"#;
    for (owner, field) in [("Box", "Integer"), ("Box[T]", "T")] {
        let sig = format!(r#"
class {owner}
  @x: {field}
  def initialize: ({field} x) -> void
  def value: () -> {field}
  def self?.shout_instance: (String x) -> String
  def self?.shout: (String x) -> String
  def self.control: (String x) -> String
  def self?.item: () -> String?
  def number: () -> String
end
"#);
        for (files, gem) in [(vec![sig.as_str()], None), (vec![], Some(sig.as_str()))] {
            // No call to shout or control supplies their parameter types.
            let app = receiver_app(ruby, &files, gem, "Box.item");
            let nullable = Ty::Union { variants: vec![Ty::Str, Ty::Nil].into() };
            assert_item_signatures(&app, nullable.clone(), nullable.clone());
            assert_eq!(probe(&app), &nullable);
            for (name, side) in [
                ("shout_instance", MethodReceiver::Instance),
                ("shout", MethodReceiver::Class),
                ("control", MethodReceiver::Class),
            ] {
                let method = app.library_classes.iter()
                    .filter(|class| class.name.0.as_str() == "Box")
                    .flat_map(|class| class.methods())
                    .find(|m| m.receiver == side && m.name.as_str() == name)
                    .unwrap();
                let Some(Ty::Fn(f)) = &method.signature else { panic!("missing {owner}.{name}") };
                assert_eq!(*f.params[0].ty, Ty::Str, "{owner}.{name} gem={gem:?}");
            }
            // Only the instance has a declaration for number.
            assert_eq!(result(&app, "Box", "number", MethodReceiver::Class), Ty::Int);
        }
    }
}

#[test]
fn dual_declarations_override_each_receiver_independently() {
    let ruby = "class Box\n def item; 1; end\n def self.item; 1; end\nend\n";
    let dual = "class Box[T]\n def self?.item: () -> Integer\nend\n";
    let class = "class Box[T]\n def self.item: () -> Integer?\nend\n";
    let instance = "class Box[T]\n def item: () -> Integer?\nend\n";
    let nullable = Ty::Union { variants: vec![Ty::Int, Ty::Nil].into() };
    for (files, gem, reader, factory) in [
        (vec![dual], Some(class), Ty::Int, Ty::Int),
        (vec![dual, instance], None, nullable.clone(), Ty::Int),
        (vec![class], Some(dual), Ty::Int, nullable),
    ] {
        let app = receiver_app(ruby, &files, gem, "Box.item");
        assert_item_signatures(&app, reader, factory.clone());
        assert_eq!(probe(&app), &factory);
    }
}

#[test]
fn dual_self_keeps_an_unrelated_signature_in_the_same_sidecar() {
    let ruby = "class Box\n def item; self; end\n def label; \"ok\"; end\nend\n";
    for owner in ["Box", "Box[T]"] {
        let sig = format!("class {owner}\n def self?.item: () -> self\n def label: () -> String?\nend\n");
        for (files, gem) in [(vec![sig.as_str()], None), (vec![], Some(sig.as_str()))] {
            let app = receiver_app(ruby, &files, gem, "Box.new.label");
            // Body inference alone gives String, not the declared String?.
            assert_eq!(probe(&app), &Ty::Union { variants: vec![Ty::Str, Ty::Nil].into() });
        }
    }
}
