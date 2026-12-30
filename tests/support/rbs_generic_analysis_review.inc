#[test]
fn class_factories_type_attached_blocks_without_changing_their_result() {
    use roundhouse::expr::ExprNode;
    let classes = parse_library_with_rbs(
        br#"
class Box
  def initialize(item); @item = item; end
  def self.make; new(1) { 42.to_s }; end
  def self.inherited_factory; self.new(1) { 42.to_s }; end
end
"#,
        r#"
class Box[T]
  @item: T
  def initialize: (T item) -> void
  def self.make: () -> Box[Integer]
  def self.inherited_factory: () -> instance
end
"#,
        "factory.rb",
    )
    .unwrap();
    for name in ["make", "inherited_factory"] {
        let method = classes[0]
            .methods()
            .find(|m| m.name.as_str() == name)
            .unwrap();
        let ExprNode::Send {
            block: Some(block), ..
        } = &*method.body.node
        else {
            panic!("expected a block on {name}'s constructor")
        };
        let ExprNode::Lambda { body, .. } = &*block.node else {
            panic!("expected a literal block")
        };
        assert_eq!(body.ty, Some(Ty::Str));
        assert!(matches!(&block.ty, Some(Ty::Fn(sig)) if *sig.ret == Ty::Str));
        if name == "make" {
            assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), "Box[Integer]");
        } else {
            assert_eq!(method.body.ty, Some(Ty::SelfInstance));
        }
    }
}

#[test]
fn literal_tuple_indexes_lose_their_slot_after_mutation() {
    let classes = parse_library_with_rbs(
        br#"
class Pairer
  def pair; [1, "x"]; end
  def run; t = pair; t.reverse!; t[0].upcase; end
  def branch(flag); t = pair; t.reverse! if flag; t[0]; end
  def joined(flag); if flag; t = pair; t.reverse!; else; t = pair; end; t[0]; end
  def assigned; t = pair; v = t; t, u = pair, t; u.reverse!; v[0]; end
  def copied; t = pair; f = -> { t.reverse! }; t = pair; f, g = nil, f; g.call; t[0]; end
  def replaced; t = pair; u = t; v = pair; t, _ = v, 0; u.reverse!; t[0]; end
  def nested_alias(flag); t = pair; u = t; if flag; u.reverse!; t[0]; else; t[0]; end; end
  def block_alias(rows); t = pair; u = t; rows.map { |_| x = t[0]; u.reverse!; x }; end
  def shift_rebind; t = pair; u = t; u = u.shift; t[0]; end
  def call_rebind; t = pair; f = -> { t.reverse! }; t = pair; f = f.call; t[0]; end
  def call_alias; t = pair; f = -> { t.reverse! }; g = f; t = pair; g.call; t[0]; end
  def through_alias; t = pair; u = t; u.reverse!; t[0]; end
  def through_chain; t = pair; u = t; v = u; u = pair; v[0] = "y"; t[0]; end
  def through_source; t = u = pair; t.reverse!; u[0]; end
  def closure; t = pair; f = -> { t.reverse! }; t = pair; f.call; t[0]; end
  def read_only; t = pair; u = t; u.reverse; t[0]; end
  def detached; t = pair; u = t; t = pair; u.reverse!; t[0]; end
  def shadow_alias(rows); t = pair; u = t; rows.each { |u| u.clear }; t[0]; end
  def after_call; t = pair; f = -> { t.reverse! }; f.call; t = pair; t[0]; end
  def multi; t = pair; t[0], y = "y", 2; t[0]; end
  def write; t = pair; t[0] = "y"; t[0].upcase; end
  def repeated(n)
    t = pair
    while n > 0
      t.reverse!
      n -= 1
    end
    t[0]
  end
  def before_flip(rows); rows.map { |t| n = t[0]; t.reverse!; n }; end
  def shadow(t, rows); rows.each { |t| t.clear }; t[0]; end
  def capture(t, rows); rows.each { |row| t.reverse! }; t[0]; end
  def unchanged; t = pair; t.reverse; t[0]; end
  def rebound; t = pair; t.reverse!; t = pair; t[0]; end
end
"#,
        r#"
class Pairer
  def pair: () -> [Integer, String]
  def run: () -> String
  def branch: (bool flag) -> (Integer | String | nil)
  def joined: (bool flag) -> (Integer | String | nil)
  def assigned: () -> (Integer | String | nil)
  def copied: () -> (Integer | String | nil)
  def replaced: () -> Integer
  def nested_alias: (bool flag) -> (Integer | String | nil)
  def block_alias: (Array[Integer] rows) -> Array[Integer | String | nil]
  def shift_rebind: () -> (Integer | String | nil)
  def call_rebind: () -> (Integer | String | nil)
  def call_alias: () -> (Integer | String | nil)
  def through_alias: () -> (Integer | String | nil)
  def through_chain: () -> (Integer | String | nil)
  def through_source: () -> (Integer | String | nil)
  def closure: () -> (Integer | String | nil)
  def read_only: () -> Integer
  def detached: () -> Integer
  def shadow_alias: (Array[Array[Integer]] rows) -> Integer
  def after_call: () -> Integer
  def multi: () -> (Integer | String | nil)
  def write: () -> String
  def repeated: (Integer n) -> (Integer | String | nil)
  def before_flip: (Array[[Integer, String]] rows) -> Array[Integer]
  def shadow: ([Integer, String] t, Array[Array[Integer]] rows) -> Integer
  def capture: ([Integer, String] t, Array[Array[Integer]] rows) -> (Integer | String | nil)
  def unchanged: () -> Integer
  def rebound: () -> Integer
end
"#,
        "pairer.rb",
    )
    .unwrap();
    let result = |name: &str| {
        classes[0]
            .methods()
            .find(|m| m.name.as_str() == name)
            .unwrap()
            .body
            .ty
            .as_ref()
            .unwrap()
    };
    assert_eq!(result("run"), &Ty::Str);
    let Ty::Union { variants } = result("branch") else {
        panic!("expected a union after conditional mutation")
    };
    assert_eq!(variants.len(), 2);
    assert!(variants.contains(&Ty::Nil));
    let Some(Ty::Union { variants: slots }) = variants.iter().find(|ty| **ty != Ty::Nil) else {
        panic!("expected both tuple slots before adding nil")
    };
    assert_eq!(slots.len(), 2);
    assert!(slots.contains(&Ty::Int) && slots.contains(&Ty::Str));
    fn includes(ty: &Ty, expected: &Ty) -> bool {
        ty == expected || matches!(ty, Ty::Union { variants } if variants.iter().any(|t| includes(t, expected)))
    }
    assert!(includes(result("nested_alias"), &Ty::Int));
    assert!(includes(result("nested_alias"), &Ty::Str));
    assert!(matches!(result("block_alias"), Ty::Array { elem } if &**elem == result("branch")));
    for method in ["joined", "assigned", "copied", "through_alias", "through_chain", "through_source", "closure", "shift_rebind", "call_rebind", "call_alias"] {
        assert_eq!(result(method), result("branch"), "{method}");
    }
    for method in ["replaced", "read_only", "detached", "shadow_alias", "after_call"] {
        assert_eq!(result(method), &Ty::Int, "{method}");
    }
    assert_eq!(result("multi"), result("branch"));
    assert_eq!(result("write"), &Ty::Str);
    assert_eq!(result("repeated"), result("branch"));
    assert!(matches!(result("before_flip"), Ty::Array { elem } if **elem == Ty::Int));
    assert_eq!(result("shadow"), &Ty::Int);
    assert_eq!(result("capture"), result("branch"));
    assert_eq!(result("unchanged"), &Ty::Int);
    assert_eq!(result("rebound"), &Ty::Int);
}

#[test]
fn dual_rbs_methods_supply_both_runtime_receivers() {
    let ruby = br#"
class Box
  def shout(x); x.upcase; end
  def self.shout(x); x.upcase; end
end
"#;
    for owner in ["Box", "Box[T]"] {
        let sig = format!("class {owner}\n def self?.shout: (String x) -> String\nend\n");
        let classes = parse_library_with_rbs(ruby, &sig, "box.rb").unwrap();
        assert_eq!(classes[0].methods().count(), 2);
        for method in classes[0].methods() {
            assert_eq!(method.body.ty, Some(Ty::Str));
        }
        for receiver in ["", "self."] {
            let one_side = sig.replace("self?.", receiver);
            let error = parse_library_with_rbs(ruby, &one_side, "box.rb").unwrap_err();
            assert!(error.contains("no matching RBS signature"), "{error}");
        }
    }
}

#[test]
fn dual_rbs_singleton_without_instance_uses_nominal_type() {
    let classes = parse_library_with_rbs(
        b"class T; end\nclass Box\n def self.item; T.new; end\nend",
        "class T\nend\nclass Box[T]\n def self?.item: () -> T\nend",
        "box.rb",
    ).unwrap();
    let method = classes.iter().flat_map(|c| c.methods()).find(|m| m.name.as_str() == "item").unwrap();
    assert!(matches!(&method.signature, Some(Ty::Fn(sig))
        if matches!(sig.ret.as_ref(), Ty::Class { id, .. } if id.0.as_str() == "T")));
}

#[test]
fn dual_rbs_scopes_match_separate_declarations() {
    use roundhouse::dialect::MethodReceiver::{Class, Instance};
    use roundhouse::rbs::{
        parse_instance_method_names, parse_signatures, parse_signatures_on,
        parse_unambiguous_instance_method_names,
    };
    let dual = "class Box[T]\n def self?.item: () -> Array[self]\nend\n";
    let instance = dual.replace("self?.", "");
    assert_eq!(
        parse_signatures_on(dual, Some(Instance)).unwrap(),
        parse_signatures_on(&instance, Some(Instance)).unwrap()
    );
    assert_eq!(parse_app_signatures(dual).unwrap(), parse_app_signatures(&instance).unwrap());
    assert_eq!(parse_signatures(dual).unwrap().methods, parse_signatures(&instance).unwrap().methods);
    let singleton = dual.replace("self?.", "self.").replace("[self]", "[untyped]");
    assert_eq!(parse_signatures_on(dual, Some(Class)).unwrap(), parse_app_signatures(&singleton).unwrap());
    assert!(parse_app_signatures(&dual.replace("self?.", "self.")).unwrap_err().contains("SelfType"));
    let ruby = b"class Box\n def item; self; end\n def label; \"ok\"; end\nend";
    let sig = "class Box\n def self?.item: () -> self\n def label: () -> String\nend";
    parse_library_with_rbs(ruby, sig, "dual.rb").unwrap();

    let dual = "class Box[T]\n def self?.item: (T x) -> Array[T]\nend\n";
    for (side, prefix) in [(Instance, ""), (Class, "self.")] {
        assert_eq!(
            parse_signatures_on(dual, Some(side)).unwrap(),
            parse_signatures_on(&dual.replace("self?.", prefix), Some(side)).unwrap()
        );
    }
    let id = ClassId(Symbol::from("Box"));
    let item = Symbol::from("item");
    assert!(parse_instance_method_names(dual).unwrap()[&id].contains(&item));
    assert!(!parse_unambiguous_instance_method_names(dual).unwrap()[&id].contains(&item));
}
