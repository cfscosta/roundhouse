// Shared by `constructor_extend_forwardable` and its Spinel twin.

fn gadget(extend: &str) -> String {
    format!(
        "require \"forwardable\"\n\nclass Gadget\n  Settings = Struct.new(:label, :size)\n\n  {extend}\n  def_delegators :@settings, :label, :size\n\n  def self.settings\n    Settings.new(\"plain\", 1)\n  end\n\n  attr_reader :value\n\n  def initialize(value, parent = nil, settings: Gadget.settings, label: settings.label, size: settings.size)\n    @value = value\n    @parent = parent\n    @settings = Settings.new(label, size)\n  end\nend\n"
    )
}

const MAKER: &str = "module GadgetMaker\n  def self.build(value, **options)\n    Gadget.new(value, **options)\n  end\n\n  def self.standard\n    @standard ||= Gadget.new({}, :label => \"std\", :size => 3)\n  end\nend\n";

const SCRIPT: &str = "g = GadgetMaker.build(1, size: 7)\nraise [g.label, g.size].inspect unless [g.label, g.size] == [\"plain\", 7]\ns = GadgetMaker.standard\nraise [s.label, s.size].inspect unless [s.label, s.size] == [\"std\", 3]\nputs \"forwardable constructor passed\"\n";

fn app(extend: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/gadget.rb", &gadget(extend)).write("app/models/gadget_maker.rb", MAKER)
}
