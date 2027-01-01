# What rubyzip answers, one line each: `tests/rubyzip_forms.expected` is what the gem (3.7.0) printed for it.
# `require "zip"` in place of the first line runs it against the gem.
require_relative "rubyzip"
require "fileutils"
require "stringio"
require "tempfile"
$stdout.sync = true

ROOT = File.expand_path(ARGV[0] || "tmp-forms")
FileUtils.rm_rf(ROOT)
FileUtils.mkdir_p(ROOT)

def at(name)
  File.join(ROOT, name)
end

def show(label, value)
  puts label + ": " + value.inspect.gsub(ROOT, "ROOT")
end

def refused(label)
  yield
  puts label + ": nothing raised"
rescue StandardError => e
  puts label + ": " + e.class.name.to_s + " " + e.message.gsub(ROOT, "ROOT")
end

def names(path)
  found = []
  Zip::File.open(path) { |zip| zip.each { |entry| found << entry.name } }
  found
end

def body(path, name)
  Zip::File.open(path) { |zip| zip.read(name) }
end

File.write(at("a.txt"), "text of a\n")
File.write(at("b.txt"), "b" * 5000)
FileUtils.mkdir_p(at("dir/sub"))
File.write(at("dir/one.txt"), "one")
File.write(at("dir/sub/two.txt"), "two")
File.chmod(0o600, at("a.txt"))
STAMP = Time.local(2024, 5, 6, 7, 8, 10)
File.utime(STAMP, STAMP, at("a.txt"))

# Made from nothing.
made = at("made.zip")
Zip::File.open(made, create: true) do |zip|
  zip.get_output_stream("hello.txt") { |io| io.write("hello") }
  zip.get_output_stream("lines.txt") do |io|
    io.puts "one"
    io.print "two"
    io << "\n" << "three"
  end
  zip.add("a.txt", at("a.txt"))
  zip.add_stored("stored.txt", at("b.txt"))
  zip.mkdir("folder")
  zip.add("folder/b.txt", at("b.txt"))
  zip.comment = "about it"
  show "size before", zip.size
  show "names before", zip.entries.map { |e| e.name }
  show "read before", zip.read("hello.txt")
end
show "exists", File.exist?(made)
show "names", names(made)
show "hello", body(made, "hello.txt")
show "lines", body(made, "lines.txt")
show "b", body(made, "folder/b.txt").bytesize
Zip::File.open(made) do |zip|
  show "comment", zip.comment
  show "name", zip.name
  show "to_s", zip.to_s
  show "size", zip.size
  show "needs commit", zip.commit_required?
  zip.each do |e|
    show "entry " + e.name, [e.size, e.compression_method, e.crc, e.ftype, e.directory?, e.file?, e.symlink?, e.comment]
  end
  a = zip.find_entry("a.txt")
  show "mtime", a.time.strftime("%Y-%m-%d %H:%M:%S")
  show "perms", a.unix_perms.to_i.to_s(8)
  show "folder perms", zip.find_entry("folder").unix_perms.to_i.to_s(8)
  hello = zip.find_entry("hello.txt")
  show "now", (Time.now - hello.time).abs < 120
  show "hello perms", hello.unix_perms.to_i.to_s(8)
  show "compressed", [hello.compressed_size, zip.find_entry("stored.txt").compressed_size]
  show "by folder name", zip.find_entry("folder").name
  show "missing", zip.find_entry("nope").nil?
  show "get_entry", zip.get_entry("hello.txt").to_s
  show "parent", zip.get_entry("folder/b.txt").parent_as_string
  refused("get_entry missing") { zip.get_entry("nope") }
  refused("read missing") { zip.read("nope") }
  show "read an entry", zip.read(hello)
  show "glob", zip.glob("*.txt").map { |e| e.name }
  show "glob deep", zip.glob("**/*.txt").map { |e| e.name }
  seen = []
  zip.glob("folder/*") { |e| seen << e.name }
  show "glob block", seen
  show "map", zip.map { |e| e.name.length }
  show "select", zip.select { |e| e.file? }.map { |e| e.name }
  show "reject", zip.reject { |e| e.file? }.length
  show "count", zip.count
  show "find", zip.find { |e| e.name.start_with?("l") }.name
  show "any", zip.any? { |e| e.directory? }
  show "sort_by", zip.sort_by { |e| e.name }.map { |e| e.name }
  show "sum", zip.sum { |e| e.size }
  show "first", zip.first.name
  show "to_a", zip.to_a.length
  show "each_with_index", zip.each_with_index.map { |e, i| i.to_s + e.name }.length
  show "sorted", zip.entries.sort.map { |e| e.name }
end

# Opened to be read, as streams are.
Zip::File.open(made) do |zip|
  entry = zip.get_entry("lines.txt")
  entry.get_input_stream do |io|
    show "gets", io.gets
    show "rest", io.read
    show "after", io.read
    show "after of a length", io.read(3)
    show "eof", io.eof?
  end
  zip.get_input_stream("lines.txt") { |io| show "each_line", io.each_line.to_a }
  zip.get_input_stream("lines.txt") { |io| show "readlines", io.readlines }
  parts = []
  entry.get_input_stream do |io|
    while (part = io.read(4))
      parts << part
    end
  end
  show "parts", parts
  show "value of the block", entry.get_input_stream { |io| io.read.length }
  stream = entry.get_input_stream
  show "a stream", stream.read(3)
  show "sysread", stream.sysread(2)
end

# Changed.
Zip::File.open(made) do |zip|
  zip.remove("lines.txt")
  zip.rename("hello.txt", "renamed.txt")
  zip.replace("a.txt", at("b.txt"))
  zip.get_output_stream("stored.txt") { |io| io.write("anew") }
  show "needs commit then", zip.commit_required?
end
show "changed", names(made)
show "renamed", body(made, "renamed.txt")
show "replaced", body(made, "a.txt").bytesize
show "written over", body(made, "stored.txt")
show "comment kept", Zip::File.open(made) { |zip| zip.comment }
Zip::File.open(made) do |zip|
  refused("add twice") { zip.add("a.txt", at("a.txt")) }
  zip.add("a.txt", at("a.txt")) { true }
  refused("rename onto") { zip.rename("renamed.txt", "a.txt") }
  refused("mkdir twice") { zip.mkdir("folder") }
  refused("remove missing") { zip.remove("nope") }
  refused("rename missing") { zip.rename("nope", "x") }
  refused("replace missing file") { zip.replace("a.txt", at("nope.txt")) }
  refused("absolute name") { zip.get_output_stream("/abs.txt") { |io| io.write("x") } }
  refused("stream to a folder") { zip.get_output_stream("dir/") { |io| io.write("x") } }
  zip.commit
  show "committed", zip.commit_required?
  show "a again", zip.read("a.txt")
end
before = File.binread(made)
Zip::File.open(made) { |zip| zip.read("a.txt") }
show "left alone", File.binread(made) == before

# What is not there, or is no archive.
refused("no file") { Zip::File.open(at("none.zip")) { |zip| zip.size } }
File.write(at("empty.zip"), "")
refused("an empty file") { Zip::File.open(at("empty.zip")) { |zip| zip.size } }
File.write(at("bad.zip"), "not a zip, whatever its name says it is")
refused("not a zip") { Zip::File.open(at("bad.zip")) { |zip| zip.size } }
Zip::File.open(at("empty.zip"), create: true) { |zip| zip.get_output_stream("x") { |io| io.write("x") } }
show "an empty file made one", names(at("empty.zip"))
Zip::File.open(at("bare.zip"), create: true) { |zip| zip.size }
show "with nothing in it", [File.size(at("bare.zip")), names(at("bare.zip"))]
refused("raised in the block") { Zip::File.open(at("raised.zip"), create: true) { |zip| zip.get_output_stream("x") { |io| io.write("x") }; raise ArgumentError, "stop" } }
show "written all the same", names(at("raised.zip"))

# Without a block.
held = Zip::File.open(at("held.zip"), create: true)
io = held.get_output_stream("open.txt")
io.write("written")
refused("read while open") { held.read("open.txt") }
io.close
held.close
show "held", body(at("held.zip"), "open.txt")
again = Zip::File.new(at("held.zip"))
show "new", again.entries.map { |e| e.name }

# A temporary file, and an IO.
temp = Tempfile.new(["made", ".zip"])
Zip::File.open(temp, create: true) { |zip| zip.get_output_stream("t") { |out| out.write("temp") } }
show "a Tempfile", names(temp.path)
temp.close!

# Taken out.
out = at("out")
FileUtils.mkdir_p(out)
Zip::File.open(made) do |zip|
  zip.extract("a.txt", "a.txt", destination_directory: out)
  show "extracted", File.read(File.join(out, "a.txt"))
  show "its mode", (File.stat(File.join(out, "a.txt")).mode & 0o777).to_s(8)
  show "its time", File.mtime(File.join(out, "a.txt")).strftime("%Y-%m-%d %H:%M:%S")
  refused("there already") { zip.extract("a.txt", "a.txt", destination_directory: out) }
  zip.extract("a.txt", "a.txt", destination_directory: out) { true }
  zip.get_entry("renamed.txt").extract("other.txt", destination_directory: out)
  show "by another name", File.read(File.join(out, "other.txt"))
  zip.get_entry("folder").extract(destination_directory: out)
  show "a folder", File.directory?(File.join(out, "folder"))
  zip.get_entry("folder/b.txt").extract(destination_directory: out)
  show "inside it", File.size(File.join(out, "folder/b.txt"))
end
all = at("all")
Zip::File.open(made) { |zip| zip.extract_all(all) }
show "extract_all", Dir.glob(File.join(all, "**/*")).sort.map { |f| f.sub(all, "") }
Zip::File.extract_all(made, at("all2"))
show "File.extract_all", Dir.glob(File.join(at("all2"), "**/*")).length
tree = at("tree.zip")
Zip::File.open(tree, create: true) { |zip| zip.add_recursive(at("dir"), prefix: "top") }
show "add_recursive", names(tree)
Zip::File.add_recursive(at("tree2.zip"), at("dir"))
show "File.add_recursive", names(at("tree2.zip"))
listed = []
Zip::File.foreach(tree) { |e| listed << e.name }
show "foreach", listed
show "count_entries", Zip::File.count_entries(tree)

# Streams of their own.
Zip::OutputStream.open(at("stream.zip")) do |zos|
  zos.put_next_entry("one.txt")
  show "write", zos.write("first")
  zos << " and " << "second"
  zos.print "!", "?"
  zos.puts "line"
  zos.printf("%03d", 7)
  entry = zos.put_next_entry("two.txt", "its comment", nil, Zip::Entry::STORED)
  show "put_next_entry", entry.name
  zos.write("kept as it is")
  zos.put_next_entry("three.txt", nil, nil, Zip::Entry::DEFLATED, Zlib::BEST_COMPRESSION)
  zos.write("z" * 1000)
  zos.put_next_entry("empty.txt")
  zos.put_next_entry("made/")
  zos.comment = "of the stream"
end
Zip::File.open(at("stream.zip")) do |zip|
  zip.each { |e| show "stream " + e.name, [e.size, e.compression_method, e.comment, e.ftype, e.unix_perms] }
  show "stream comment", zip.comment
  show "stream body", zip.read("one.txt")
  show "small", zip.get_entry("three.txt").compressed_size < 50
end
buffer = Zip::OutputStream.write_buffer do |zos|
  zos.put_next_entry("in/memory.txt")
  zos.write "kept in memory"
end
show "position", buffer.pos == buffer.size
show "unread", buffer.read
buffer.rewind
show "signature", buffer.read(4)
bytes = buffer.string
show "string", bytes.byteslice(0, 2)
given = StringIO.new
Zip::OutputStream.write_buffer(given) do |zos|
  zos.put_next_entry("given.txt")
  zos.write "to an IO of ours"
end
given.rewind
show "given", given.read.byteslice(0, 2)
refused("no entry yet") { Zip::OutputStream.write_buffer { |zos| zos.write("x") } }
closed = Zip::OutputStream.new(at("closed.zip"))
closed.put_next_entry("c")
closed.close
refused("closed") { closed.put_next_entry("d") }

Zip::InputStream.open(at("stream.zip")) do |zis|
  while (entry = zis.get_next_entry)
    show "next " + entry.name, [zis.read.bytesize, zis.eof?]
  end
end
given.rewind
Zip::InputStream.open(given) { |zis| show "from an IO", [zis.get_next_entry.name, zis.gets] }
inside = Zip::File.open_buffer(bytes)
show "open_buffer", inside.read("in/memory.txt")
changed = StringIO.new(bytes.dup)
Zip::File.open_buffer(changed) { |zip| zip.get_output_stream("more.txt") { |o| o.write("more") } }
show "open_buffer changed", Zip::File.open_buffer(changed.string).entries.map { |e| e.name }
copied = Zip::OutputStream.write_buffer do |zos|
  Zip::File.open(at("stream.zip")) do |zip|
    zip.each do |e|
      next if e.directory?
      zos.put_next_entry(e.name)
      zos.write(e.get_input_stream.read)
    end
  end
end
show "copied", Zip::File.open_buffer(copied.string).entries.map { |e| [e.name, e.size] }

# Written twice, over itself, and under a name it has.
pair = Zip::OutputStream.write_buffer do |zos|
  zos.put_next_entry("a", nil, nil, Zip::Entry::STORED)
  zos.write("A")
  zos.put_next_entry("b", nil, nil, Zip::Entry::STORED)
  zos.write("B")
end
twice = Zip::File.open_buffer(pair.string)
twice.remove("a")
first = twice.write_buffer(StringIO.new).string
second = twice.write_buffer(StringIO.new).string
show "written twice", [first, second].map { |b| Zip::File.open_buffer(b).read("b") }
File.binwrite(at("over.zip"), pair.string)
Zip::File.open(at("over.zip")) { |zip| zip.get_output_stream(zip.get_entry("a")) { |o| o.write("anew") } }
show "over its own entry", [body(at("over.zip"), "a"), names(at("over.zip"))]
tagged = Zip::File.open_buffer(pair.string) { |zip| zip.comment = "tag" }
show "a String's answer", Zip::File.open_buffer(tagged.string).comment
same = Zip::OutputStream.write_buffer do |zos|
  zos.put_next_entry("a.txt")
  zos.write("first")
  zos.put_next_entry("b.txt")
  zos.put_next_entry("a.txt")
  zos.write("last")
end
show "a name twice", Zip::File.open_buffer(same.string).entries.map { |e| [e.name, e.size] }

# Archives of other tools: a field of their own, a name in another encoding, ZIP64 though small.
def hand_made(name, extra, wide)
  local = [0x04034B50, 20, 0, 0, 0, 0x21, 0x8CDC1683, 1, 1, name.bytesize, 0].pack("VvvvvvVVVvv") + name.b + "x"
  central = [0x02014B50, 0x0314, 20, 0, 0, 0, 0x21, 0x8CDC1683, 1, 1, name.bytesize, extra.bytesize, 0, 0, 0, 0x81A40000, 0].pack("VvvvvvvVVVvvvvvVV") + name.b + extra.b
  at = local.bytesize
  size = central.bytesize
  out = (local + central).b
  if wide
    out << [0x06064B50, 44, 0, 45, 45, 0, 0, 1, 0, 1, 0, size, 0, at, 0].pack("VVVvvVVVVVVVVVV")
    out << [0x07064B50, 0, at + size, 0, 1].pack("VVVVV")
    out << [0x06054B50, 0, 0, 0xFFFF, 0xFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0].pack("VvvvvVVv")
  else
    out << [0x06054B50, 0, 0, 1, 1, size, at, 0].pack("VvvvvVVv")
  end
  out
end
show "ZIP64", Zip::File.open_buffer(hand_made("a", "", true)).read("a")
legacy = Zip::File.open_buffer(hand_made("caf\xE9.txt".b, "", false))
show "another encoding", [legacy.entries[0].name.bytes, legacy.read(legacy.entries[0])]
File.binwrite(at("field.zip"), hand_made("a", [0xCAFE, 3].pack("vv") + "tag", false))
Zip::File.open(at("field.zip")) { |zip| zip.rename("a", "renamed") }
show "its field", File.binread(at("field.zip")).include?([0xCAFE, 3].pack("vv") + "tag")
Zip::File.open(made) { |zip| zip.get_input_stream("a.txt") { |i| show "to a limit", [i.gets(nil, 4), i.gets("\n", 3), i.gets] } }

# Entries made by hand, and their times.
entry = Zip::Entry.new("x.zip", "by/hand.txt", comment: "mine", time: STAMP)
show "by hand", [entry.name, entry.comment, entry.size, entry.compression_method, entry.ftype, entry.time.strftime("%F %T"), entry.parent_as_string]
Zip::OutputStream.open(at("hand.zip")) do |zos|
  zos.put_next_entry(entry)
  zos.write("by hand")
end
Zip::File.open(at("hand.zip")) { |zip| show "hand", zip.map { |e| [e.name, e.comment, e.time.strftime("%F %T"), e.size] } }
Zip::File.open(at("timed.zip"), create: true) { |zip| zip.get_output_stream("t.txt", time: STAMP, permissions: 0o640, comment: "noted") { |o| o.write("t") } }
Zip::File.open(at("timed.zip")) { |zip| show "timed", zip.map { |e| [e.time.strftime("%F %T"), e.unix_perms.to_i.to_s(8), e.comment] } }
Zip::File.open(at("timed.zip")) do |zip|
  e = zip.get_entry("t.txt")
  e.time = Time.local(2020, 1, 2, 3, 4, 5)
  e.comment = "changed"
end
Zip::File.open(at("timed.zip")) { |zip| show "set", zip.map { |e| [e.time.strftime("%F %T"), e.comment, zip.read(e)] } }
show "safe", [Zip::Entry.new("", "a/b").name_safe?, Zip::Entry.new("", "../b").name_safe?, Zip::Entry.new("", "a/../../b").name_safe?]
Zip::File.open(at("evil.zip"), create: true) { |zip| zip.get_output_stream("../evil.txt") { |o| o.write("x") } }
Zip::File.open(at("evil.zip")) { |zip| zip.extract_all(at("evil")) }
show "nothing outside", File.exist?(at("evil.txt"))
Zip::File.open(at("wide.zip"), create: true) { |zip| zip.get_output_stream("日本.txt") { |o| o.write("字") } }
Zip::File.open(at("wide.zip")) { |zip| show "a wide name", [zip.entries[0].name.bytes.length, zip.read(zip.entries[0]).bytes.length] }

# The library's settings.
Zip.sort_entries = true
show "sorted names", names(at("stream.zip"))
Zip.sort_entries = false
Zip.continue_on_exists_proc = true
Zip::File.open(made) { |zip| zip.add("a.txt", at("b.txt")) }
show "goes on", body(made, "a.txt").bytesize
Zip.continue_on_exists_proc = false
Zip.on_exists_proc = true
Zip::File.open(made) { |zip| zip.extract("a.txt", "a.txt", destination_directory: out) }
show "writes over", File.size(File.join(out, "a.txt"))
Zip.on_exists_proc = false
Zip.default_compression = Zlib::NO_COMPRESSION
Zip::File.open(at("plain.zip"), create: true) { |zip| zip.get_output_stream("p") { |o| o.write("p" * 100) } }
show "not compressed", Zip::File.open(at("plain.zip")) { |zip| [zip.entries[0].compressed_size, zip.entries[0].compression_method] }
Zip.default_compression = Zlib::DEFAULT_COMPRESSION
puts "done"
