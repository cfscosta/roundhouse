# frozen_string_literal: true
# rubyzip's `Zip` over Zlib, for Spinel: archives read and written, as the gem's 3.x does.
#
# The ruby family loads the gem itself (`project::ruby_runtime_files`).
# Not here: encryption, writing ZIP64, `Zip::File.split` and `zip/filesystem`.
require "fileutils"
require "pathname"
require "stringio"
require "zlib"

module RoundhouseZipIO
  def self.read_bytes(path)
    File.open(path, "rb") { |f| f.read }.to_s
  end

  def self.open_write(path)
    File.open(path, "wb")
  end

  # Here and not in `Zip::File`, where `File` is the archive.
  def self.size(path)
    File.exist?(path) ? File.size(path) : -1
  end

  def self.exist?(path)
    File.exist?(path)
  end

  def self.directory?(path)
    File.directory?(path)
  end

  def self.symlink?(path)
    File.symlink?(path)
  end

  def self.readable?(path)
    File.readable?(path)
  end

  def self.link(path)
    File.readlink(path)
  end

  def self.mode(path)
    File.stat(path).mode & 0o7777
  end

  def self.mtime(path)
    File.mtime(path)
  end

  def self.absolute(path)
    File.expand_path(path)
  end

  def self.dirname(path)
    File.dirname(path)
  end

  def self.children(path)
    Dir.children(path).sort
  end

  def self.matches?(pattern, name, flags)
    File.fnmatch(pattern, name, flags)
  end

  def self.write(path, bytes)
    File.open(path, "wb") { |f| f.write(bytes) }
  end

  def self.restore(path, mode, time)
    File.chmod(mode, path)
    File.utime(time, time, path)
  end

  def self.replace(path, bytes, mode)
    temp = path + ".#{Process.pid}.#{Time.now.to_i}.tmp"
    write(temp, bytes)
    File.chmod(mode, temp) if mode >= 0
    File.rename(temp, path)
  end
end

module Zip
  # FLAGS are the settings, in this order: on_exists_proc, continue_on_exists_proc, sort_entries, unicode_names, write_zip64_support,
  # warn_invalid_date, case_insensitive_match, validate_entry_sizes.
  # Of the gem the app locks: 2.x extracts to the path it is given, and restores neither a mode nor a time unless asked.
  MAJOR = 3

  FLAGS = [false, false, false, false, true, true, false, true]
  LEVEL = [Zlib::DEFAULT_COMPRESSION]

  def self.on_exists_proc = FLAGS[0]

  def self.on_exists_proc=(value)
    FLAGS[0] = value ? true : false
  end

  def self.continue_on_exists_proc = FLAGS[1]

  def self.continue_on_exists_proc=(value)
    FLAGS[1] = value ? true : false
  end

  def self.sort_entries = FLAGS[2]

  def self.sort_entries=(value)
    FLAGS[2] = value ? true : false
  end

  def self.unicode_names = FLAGS[3]

  def self.unicode_names=(value)
    FLAGS[3] = value ? true : false
  end

  def self.write_zip64_support = FLAGS[4]

  def self.write_zip64_support=(value)
    FLAGS[4] = value ? true : false
  end

  def self.warn_invalid_date = FLAGS[5]

  def self.warn_invalid_date=(value)
    FLAGS[5] = value ? true : false
  end

  def self.case_insensitive_match = FLAGS[6]

  def self.case_insensitive_match=(value)
    FLAGS[6] = value ? true : false
  end

  def self.validate_entry_sizes = FLAGS[7]

  def self.validate_entry_sizes=(value)
    FLAGS[7] = value ? true : false
  end

  def self.default_compression = LEVEL[0]

  def self.default_compression=(level)
    LEVEL[0] = level
  end

  class Error < StandardError
  end

  class CompressionMethodError < Error
    attr_reader :compression_method

    def initialize(method)
      @compression_method = method
      super("Unsupported compression method: #{method}.")
    end
  end

  class DecompressionError < Error
    def initialize(message)
      super("Zlib error ('#{message}') while inflating.")
    end
  end

  class DestinationExistsError < Error
    def initialize(destination)
      super("Cannot create file or directory '#{destination}'. A file already exists with that name.")
    end
  end

  DestinationFileExistsError = DestinationExistsError

  class EntryExistsError < Error
    def initialize(source, name)
      super("'#{source}' failed. Entry #{name} already exists.")
    end
  end

  class EntryNameError < Error
    def initialize(name = "")
      if name == ""
        super("Illegal entry name. Names must have fewer than 65,536 characters.")
      else
        super("Illegal entry name '#{name}'. Names must not start with '/'.")
      end
    end
  end

  class EntrySizeError < Error
    def initialize(name, size)
      super("Entry '#{name}' should be #{size}B, but is larger when inflated.")
    end
  end

  module Binary
    def self.u16(buf, pos)
      buf.getbyte(pos) | (buf.getbyte(pos + 1) << 8)
    end

    def self.u32(buf, pos)
      buf.getbyte(pos) |
        (buf.getbyte(pos + 1) << 8) |
        (buf.getbyte(pos + 2) << 16) |
        (buf.getbyte(pos + 3) << 24)
    end

    def self.u64(buf, pos)
      u32(buf, pos) | (u32(buf, pos + 4) << 32)
    end

    def self.pack_u16(n)
      out = +"".b
      out << (n & 0xFF).chr
      out << ((n >> 8) & 0xFF).chr
      out
    end

    def self.pack_u32(n)
      out = +"".b
      out << (n & 0xFF).chr
      out << ((n >> 8) & 0xFF).chr
      out << ((n >> 16) & 0xFF).chr
      out << ((n >> 24) & 0xFF).chr
      out
    end

    def self.dos_time(time)
      return 0 if time.year < 1980
      return 0xBF7D if time.year > 2107
      (time.sec / 2) + (time.min << 5) + (time.hour << 11)
    end

    def self.dos_date(time)
      return 0x0021 if time.year < 1980
      return 0xFF9F if time.year > 2107
      time.day + (time.month << 5) + ((time.year - 1980) << 9)
    end

    def self.time(date, time)
      Time.local((date >> 9) + 1980, (date >> 5) & 0xF, date & 0x1F, time >> 11, (time >> 5) & 0x3F, 2 * (time & 0x1F))
    rescue ArgumentError
      warn "WARNING: invalid date/time in zip entry." if Zip.warn_invalid_date
      Time.local(1980, 1, 1)
    end

    def self.inflate(bytes)
      inflater = Zlib::Inflate.new(-Zlib::MAX_WBITS)
      begin
        inflater.inflate(bytes)
      ensure
        inflater.close
      end
    rescue StandardError => e
      raise DecompressionError.new(e.message)
    end

    def self.deflate(bytes, level)
      deflater = Zlib::Deflate.new(level, -Zlib::MAX_WBITS)
      begin
        deflater.deflate(bytes, Zlib::FINISH)
      ensure
        deflater.close
      end
    end
  end

  # An entry's content, read as rubyzip's AbstractInputStream reads it.
  class EntryInputStream
    include Enumerable

    attr_reader :pos, :lineno

    def initialize(data)
      @data = data
      @pos = 0
      @lineno = 0
      @closed = false
    end

    def read(length = nil, buffer = nil)
      total = @data.bytesize
      left = total - @pos
      if left <= 0
        return (length.nil? || length == 0) ? +"" : nil
      end
      take = length.nil? || length > left ? left : length
      chunk = @data.byteslice(@pos, take).to_s
      @pos += take
      buffer.replace(chunk) unless buffer.nil?
      chunk
    end

    def sysread(length = nil, buffer = nil)
      read(length, buffer)
    end

    def gets(separator = "\n", limit = nil, chomp: false)
      return nil if eof?
      rest = @data.byteslice(@pos, @data.bytesize - @pos).to_s
      at = separator.nil? ? nil : rest.b.index(separator.b)
      line = at.nil? || separator.nil? ? rest : rest.byteslice(0, at + separator.bytesize).to_s
      line = line.byteslice(0, limit).to_s if !limit.nil? && line.bytesize > limit
      @pos += line.bytesize
      @lineno += 1
      chomp && !separator.nil? ? line.chomp(separator) : line
    end

    def readline(separator = "\n", chomp: false)
      raise EOFError, "end of file reached" if eof?
      gets(separator, chomp: chomp)
    end

    def readlines(separator = "\n", chomp: false)
      lines = []
      until eof?
        lines << gets(separator, chomp: chomp).to_s
      end
      lines
    end

    def each(&block)
      readlines.each(&block)
      self
    end

    def each_line(&block)
      return readlines.each if block.nil?
      readlines.each(&block)
      self
    end

    def size
      @data.bytesize
    end

    def rewind
      @pos = 0
      @lineno = 0
      0
    end

    def eof?
      @pos >= @data.bytesize
    end

    def eof
      eof?
    end

    def close
      @closed = true
      nil
    end

    def closed?
      @closed
    end
  end

  # What is written to an entry or an archive, and read back from it.
  class BufferIO
    def initialize(initial = nil)
      @buf = initial.nil? ? (+"".b) : initial.to_s.dup.b
      @pos = 0
      @closed = false
    end

    def write(chunk)
      raise IOError, "closed stream" if @closed
      s = chunk.to_s.b
      if @pos >= @buf.bytesize
        @buf << s
      else
        tail_at = @pos + s.bytesize
        tail = tail_at < @buf.bytesize ? @buf.byteslice(tail_at, @buf.bytesize - tail_at).to_s : "".b
        @buf = @buf.byteslice(0, @pos).to_s + s + tail
      end
      @pos += s.bytesize
      s.bytesize
    end

    def <<(chunk)
      write(chunk)
      self
    end

    def print(*values)
      values.each { |value| write(value.to_s) }
      nil
    end

    def puts(*values)
      write("\n") if values.empty?
      values.flatten.each do |value|
        text = value.to_s
        write(text)
        write("\n") unless text.end_with?("\n")
      end
      nil
    end

    def printf(pattern, *values)
      write(format(pattern, *values))
      nil
    end

    def binmode
      self
    end

    def flush
      self
    end

    def string
      @buf
    end

    def bytesize
      @buf.bytesize
    end

    def size
      @buf.bytesize
    end

    def pos
      @pos
    end

    def pos=(n)
      @pos = n.to_i
    end

    def rewind
      @pos = 0
      0
    end

    def eof?
      @pos >= @buf.bytesize
    end

    def read(length = nil)
      total = @buf.bytesize
      if length.nil?
        return "" if @pos >= total
        out = @buf.byteslice(@pos, total - @pos).to_s
        @pos = total
        return out
      end
      n = length.to_i
      return +"" if n <= 0
      return nil if @pos >= total
      rem = total - @pos
      take = n < rem ? n : rem
      out = @buf.byteslice(@pos, take).to_s
      @pos += take
      out
    end

    def close
      @closed = true
      nil
    end

    def closed?
      @closed
    end
  end

  class Entry
    include Comparable

    STORED = 0
    DEFLATED = 8
    S_IFLNK = 0xA
    S_IFREG = 0x8
    S_IFDIR = 0x4

    attr_reader :name, :comment, :compressed_size, :crc, :compression_level, :fstype, :gp_flags, :unix_perms, :local_header_offset, :filepath, :ftype
    attr_accessor :restore_permissions, :restore_times, :restore_ownership

    def initialize(zipfile = "", name = "", comment: "", size: nil, compressed_size: 0, crc: 0, compression_method: DEFLATED, compression_level: nil, time: nil)
      raise EntryNameError.new(name) if name.start_with?("/")
      raise EntryNameError.new if name.length > 65_535
      @zipfile = zipfile.to_s
      @name = name
      @comment = comment.nil? ? "" : comment.to_s
      @size = size.nil? ? 0 : size
      @compressed_size = compressed_size.nil? ? 0 : compressed_size
      @crc = crc.nil? ? 0 : crc
      @compression_method = compression_method.nil? ? DEFLATED : compression_method
      @compression_level = compression_level.nil? ? Zip.default_compression : compression_level
      @time = time.nil? ? Time.now : time
      @absolute = false
      @ftype = name.end_with?("/") ? :directory : :file
      @fstype = 3
      @gp_flags = Zip.unicode_names ? 0x0800 : 0
      @unix_perms = nil
      @local_header_offset = 0
      @extra = ""
      @dirty = true
      @restore_permissions = MAJOR != 2
      @restore_times = MAJOR != 2
      @restore_ownership = false
      # Where its content is: an archive's bytes, a file, or what has been written to it.
      @archive = nil
      @raw_at = 0
      @raw_size = 0
      @raw_method = STORED
      @filepath = nil
      @written = nil
    end

    # As a central directory names it.
    def read_from(archive, method, crc, compressed_size, size, offset, made_by, attributes, flags, date, time, extra, comment)
      @archive = archive
      # Kept apart from what a write sets: an archive may be written twice.
      @raw_at = offset
      @raw_size = compressed_size
      @raw_method = method
      @compression_method = method
      @compression_level = Zlib::DEFAULT_COMPRESSION
      @crc = crc
      @compressed_size = compressed_size
      @size = size
      @local_header_offset = offset
      @fstype = made_by >> 8
      @gp_flags = flags
      @time = Binary.time(date, time)
      @comment = comment
      @extra = extra
      if @fstype == 3
        @unix_perms = (attributes >> 16) & 0o7777
        kind = (attributes >> 28) & 0xF
        @ftype = :directory if kind == S_IFDIR
        @ftype = :file if kind == S_IFREG
        @ftype = :symlink if kind == S_IFLNK
      end
      read_universal_time
      @dirty = false
      self
    end

    def size
      @size
    end

    def size=(value)
      @dirty = true
      @size = value
    end

    def name=(value)
      @dirty = true
      @name = value
    end

    def comment=(value)
      @dirty = true
      @comment = value.to_s
    end

    def unix_perms=(value)
      @dirty = true
      @unix_perms = value
    end

    def compression_method
      return STORED if @ftype == :directory || @compression_level == 0
      @compression_method
    end

    def compression_method=(value)
      @dirty = true
      @compression_method = @ftype == :directory ? STORED : value
    end

    def time
      @time
    end

    def mtime
      @time
    end

    def time=(value)
      @dirty = true
      @absolute = true
      @time = value
    end

    def mtime=(value)
      self.time = value
    end

    def dirty?
      @dirty
    end

    def encrypted?
      @gp_flags & 1 == 1
    end

    def to_s
      @name
    end

    def <=>(other)
      @name <=> other.to_s
    end

    def directory?
      @ftype == :directory
    end

    def file?
      @ftype == :file
    end

    def symlink?
      @ftype == :symlink
    end

    def name_is_directory?
      @name.end_with?("/")
    end

    def name_safe?
      clean = Pathname.new(@name).cleanpath.to_s
      !clean.start_with?("/") && clean != ".." && !clean.start_with?("../")
    end

    def parent_as_string
      path = @name.chomp("/")
      slash = path.rindex("/")
      slash.nil? ? nil : path[0, slash + 1]
    end

    def get_input_stream
      if !@written.nil? && !@written.closed?
        raise StandardError, "cannot open entry for reading while its open for writing - #{@name}"
      end
      stream = EntryInputStream.new(content)
      return stream unless block_given?
      begin
        yield(stream)
      ensure
        stream.close
      end
    end

    def write_to(stream)
      @dirty = true
      @archive = nil
      @filepath = nil
      @written = stream
    end

    def gather_fileinfo_from_srcpath(path)
      source = path.to_s
      if RoundhouseZipIO.symlink?(source)
        refuse_folder_name(source)
        @ftype = :symlink
        @unix_perms = 0o755
        @size = RoundhouseZipIO.link(source).bytesize
      else
        unless RoundhouseZipIO.exist?(source)
          raise Errno::ENOENT, source
        end
        if RoundhouseZipIO.directory?(source)
          @name += "/" unless name_is_directory?
          @ftype = :directory
        else
          refuse_folder_name(source)
          @ftype = :file
        end
        @size = RoundhouseZipIO.size(source)
        @time = RoundhouseZipIO.mtime(source)
        @unix_perms = RoundhouseZipIO.mode(source)
      end
      @archive = nil
      @written = nil
      @filepath = source
      nil
    end

    def extract(entry_path = nil, destination_directory: ".", create_parent_directories: false, &block)
      root = RoundhouseZipIO.absolute(destination_directory.to_s)
      wanted = entry_path.nil? ? @name : entry_path.to_s
      as_given = MAJOR == 2 && !entry_path.nil?
      path = RoundhouseZipIO.absolute(as_given ? wanted : root + "/" + wanted)
      unless as_given || path.start_with?(root + "/") || root == "/"
        warn "WARNING: skipped extracting '#{@name}' to '#{path}' as unsafe."
        return self
      end
      if @ftype == :directory
        extract_folder(path, &block)
      elsif @ftype == :symlink
        warn "WARNING: skipped symlink '#{path}'."
      else
        FileUtils.mkdir_p(RoundhouseZipIO.dirname(path)) if create_parent_directories
        if RoundhouseZipIO.exist?(path) && !writes_over?(path, &block)
          raise DestinationExistsError.new(path)
        end
        bytes = content
        raise EntrySizeError.new(@name, @size) if Zip.validate_entry_sizes && bytes.bytesize > @size
        RoundhouseZipIO.write(path, bytes)
        set_extra_attributes_on_path(path)
      end
      self
    end

    def set_extra_attributes_on_path(path)
      perms = @unix_perms
      mode = !@restore_permissions || perms.nil? ? RoundhouseZipIO.mode(path) : perms & 0o1777
      RoundhouseZipIO.restore(path, mode, @restore_times ? @time : RoundhouseZipIO.mtime(path))
      nil
    end

    # Written to `out` at `offset`: the local header, then the content as it is stored.
    def write_local(out, offset, bytes, method, plain_size, crc)
      @local_header_offset = offset
      @compressed_size = bytes.bytesize
      @size = plain_size
      @crc = crc
      @stored_as = method
      extra = local_extra
      header = +"".b
      header << Binary.pack_u32(0x04034B50)
      header << Binary.pack_u16(20)
      header << Binary.pack_u16(@gp_flags & ~8)
      header << Binary.pack_u16(method)
      header << Binary.pack_u16(Binary.dos_time(@time))
      header << Binary.pack_u16(Binary.dos_date(@time))
      header << Binary.pack_u32(crc)
      header << Binary.pack_u32(@compressed_size)
      header << Binary.pack_u32(@size)
      header << Binary.pack_u16(@name.bytesize)
      header << Binary.pack_u16(extra.bytesize)
      header << @name.b
      header << extra
      out.write(header)
      out.write(bytes) unless bytes.empty?
      header.bytesize + bytes.bytesize
    end

    def central_header
      perms = @unix_perms.nil? ? (@ftype == :file ? 0o644 : 0o755) : @unix_perms.to_i
      @unix_perms = perms
      kind = S_IFREG
      kind = S_IFDIR if @ftype == :directory
      kind = S_IFLNK if @ftype == :symlink
      extra = local_extra
      header = +"".b
      header << Binary.pack_u32(0x02014B50)
      header << Binary.pack_u16((3 << 8) | 52)
      header << Binary.pack_u16(20)
      header << Binary.pack_u16(@gp_flags & ~8)
      header << Binary.pack_u16(@stored_as)
      header << Binary.pack_u16(Binary.dos_time(@time))
      header << Binary.pack_u16(Binary.dos_date(@time))
      header << Binary.pack_u32(@crc)
      header << Binary.pack_u32(@compressed_size)
      header << Binary.pack_u32(@size)
      header << Binary.pack_u16(@name.bytesize)
      header << Binary.pack_u16(extra.bytesize)
      header << Binary.pack_u16(@comment.bytesize)
      header << Binary.pack_u16(0)
      header << Binary.pack_u16(1)
      header << Binary.pack_u32(((kind << 12) | (perms & 0o7777)) << 16)
      header << Binary.pack_u32(@local_header_offset)
      header << @name.b
      header << extra
      header << @comment.b
      header
    end

    # Its content as another archive holds it, not inflated and deflated again.
    def raw?
      !@archive.nil?
    end

    def raw_content
      archive = @archive.to_s
      at = @raw_at
      if at < 0 || at + 30 > archive.bytesize || Binary.u32(archive, at) != 0x04034B50
        raise Error, "Zip local header magic not found at location '#{at}'"
      end
      from = at + 30 + Binary.u16(archive, at + 26) + Binary.u16(archive, at + 28)
      raise Error, "Premature end of file. Not enough data for zip entry local header" if from + @raw_size > archive.bytesize
      @raw_size == 0 ? "" : archive.byteslice(from, @raw_size).to_s
    end

    def stored_method
      @raw_method
    end

    def content
      return "" if @ftype == :directory
      return @written.string unless @written.nil?
      path = @filepath
      unless path.nil?
        return @ftype == :symlink ? RoundhouseZipIO.link(path) : RoundhouseZipIO.read_bytes(path)
      end
      return "" if @archive.nil?
      raise Error, "A password is required to decode this zip file." if encrypted?
      raw = raw_content
      return raw if @raw_method == STORED
      raise CompressionMethodError.new(@raw_method) if @raw_method != DEFLATED
      raw.empty? ? "" : Binary.inflate(raw)
    end

    private

    def refuse_folder_name(source)
      return unless name_is_directory?
      raise ArgumentError, "entry name '#{@name}' indicates a directory entry, but '#{source}' is not a directory"
    end

    def writes_over?(path)
      return Zip.on_exists_proc unless block_given?
      yield(self, path) ? true : false
    end

    def extract_folder(path, &block)
      return if RoundhouseZipIO.directory?(path)
      if RoundhouseZipIO.exist?(path)
        raise DestinationExistsError.new(path) unless writes_over?(path, &block)
        FileUtils.rm_f(path)
      end
      FileUtils.mkdir_p(path)
      set_extra_attributes_on_path(path)
    end

    def read_universal_time
      at = 0
      while at + 4 <= @extra.bytesize
        length = Binary.u16(@extra, at + 2)
        if Binary.u16(@extra, at) == 0x5455 && length >= 5 && @extra.getbyte(at + 4) & 1 == 1
          @time = Time.at(Binary.u32(@extra, at + 5))
          @absolute = true
        end
        at += 4 + length
      end
    end

    # The modification time as it is now, then what else its archive held: not a ZIP64 field, whose sizes are of that archive.
    def local_extra
      out = +"".b
      at = 0
      while at + 4 <= @extra.bytesize
        id = Binary.u16(@extra, at)
        length = Binary.u16(@extra, at + 2)
        out << @extra.byteslice(at, 4 + length).to_s.b unless id == 0x5455 || id == 1
        at += 4 + length
      end
      return out unless @absolute
      out << "UT"
      out << Binary.pack_u16(5)
      out << 1.chr
      out << Binary.pack_u32(@time.to_i)
      out
    end
  end

  class File
    include Enumerable

    EOCD_SIG = 0x06054B50
    CD_SIG   = 0x02014B50
    # FNM_PATHNAME | FNM_DOTMATCH | FNM_EXTGLOB
    GLOB = 2 | 4 | 16

    attr_reader :name, :comment
    attr_accessor :restore_ownership, :restore_permissions, :restore_times

    def self.open(path, creates = false, create: false, restore_ownership: false, restore_permissions: MAJOR != 2, restore_times: MAJOR != 2, compression_level: nil)
      zf = new(path, create: create || creates, restore_ownership: restore_ownership, restore_permissions: restore_permissions, restore_times: restore_times, compression_level: compression_level)
      return zf unless block_given?
      begin
        yield(zf)
      ensure
        zf.close
      end
    end

    def self.open_buffer(source, create: false)
      zf = new("", create: create, bytes: source.is_a?(String) ? source : source.string)
      return zf unless block_given?
      yield(zf)
      return zf.write_buffer(BufferIO.new(source)) if source.is_a?(String)
      zf.write_buffer(source)
    end

    def self.foreach(path, &block)
      open(path) { |zip| zip.each(&block) }
    end

    def self.count_entries(path)
      open(path) { |zip| zip.size }
    end

    def self.extract_all(path, destination_directory = ".", &block)
      open(path) { |zip| zip.extract_all(destination_directory, &block) }
    end

    def self.add_recursive(path, src_dir, prefix: "", max_depth: 16, &block)
      open(path, create: true) { |zip| zip.add_recursive(src_dir, prefix: prefix, max_depth: max_depth, &block) }
    end

    def initialize(path, creates = false, create: false, restore_ownership: false, restore_permissions: MAJOR != 2, restore_times: MAJOR != 2, compression_level: nil, bytes: nil)
      @name = path.respond_to?(:path) ? path.path.to_s : path.to_s
      @create = create || creates ? true : false
      @restore_ownership = restore_ownership
      @restore_permissions = restore_permissions
      @restore_times = restore_times
      @compression_level = compression_level.nil? ? Zip.default_compression : compression_level
      @buffered = !bytes.nil?
      @mode = -1
      @comment = ""
      @dirty = false
      @entries = []
      load(bytes)
    end

    def to_s
      @name
    end

    def comment=(value)
      @dirty = true
      @comment = value.to_s
    end

    def size
      @entries.length
    end

    def entries
      Zip.sort_entries ? @entries.sort_by { |entry| key_of(entry.name) } : @entries.dup
    end

    def each(&block)
      entries.each(&block)
    end

    def glob(pattern, flags = GLOB)
      found = entries.select { |entry| RoundhouseZipIO.matches?(pattern.to_s, entry.name.chomp("/"), flags) }
      found.each { |entry| yield(entry) } if block_given?
      found
    end

    def find_entry(name)
      key = key_of(name.to_s)
      found = @entries.find { |entry| key_of(entry.name) == key }
      return nil if found.nil?
      found.restore_ownership = @restore_ownership
      found.restore_permissions = @restore_permissions
      found.restore_times = @restore_times
      found
    end

    def get_entry(name)
      found = find_entry(name)
      raise Errno::ENOENT, name.to_s if found.nil?
      found
    end

    def get_input_stream(name, &block)
      get_entry(name).get_input_stream(&block)
    end

    def read(name)
      get_entry(name).get_input_stream { |io| io.read }
    end

    def get_output_stream(name, permissions: nil, comment: nil, compression_method: nil, compression_level: nil, time: nil)
      entry = name.is_a?(Entry) ? name : Entry.new(@name, name.to_s, comment: comment, compression_method: compression_method, compression_level: compression_level, time: time)
      raise ArgumentError, "cannot open stream to directory entry - '#{entry.name}'" if entry.directory?
      entry.unix_perms = permissions
      stream = BufferIO.new
      entry.write_to(stream)
      put(entry)
      return stream unless block_given?
      begin
        yield(stream)
      ensure
        stream.close
      end
    end

    def add(name, src_path, &block)
      refuse_existing(name.to_s, "add", &block)
      entry = name.is_a?(Entry) ? name : Entry.new(@name, name.to_s, compression_level: @compression_level)
      entry.gather_fileinfo_from_srcpath(src_path)
      put(entry)
      entry
    end

    def add_stored(name, src_path, &block)
      add(Entry.new(@name, name.to_s, compression_method: Entry::STORED), src_path, &block)
    end

    def add_recursive(src_dir, prefix: "", max_depth: 16, &block)
      folder = src_dir.to_s
      raise Errno::ENOENT, folder unless RoundhouseZipIO.directory?(folder)
      raise ArgumentError, "max_depth must be at least 1" if max_depth < 1
      head = prefix.to_s
      head += "/" unless head.empty? || head.end_with?("/")
      add_folder(head, folder, 1, max_depth, &block)
      self
    end

    def mkdir(name, permission = 0o755)
      raise Errno::EEXIST, "File exists - #{name}" unless find_entry(name).nil?
      folder = name.to_s
      folder += "/" unless folder.end_with?("/")
      entry = Entry.new(@name, folder)
      entry.unix_perms = permission
      put(entry)
      entry
    end

    def remove(name)
      entry = get_entry(name)
      @dirty = true
      key = key_of(entry.name)
      @entries.reject! { |other| key_of(other.name) == key }
      entry
    end

    def rename(name, new_name, &block)
      entry = get_entry(name)
      refuse_existing(new_name.to_s, "rename", &block)
      remove(entry)
      entry.name = new_name.to_s
      put(entry)
      entry
    end

    def replace(name, src_path)
      raise Errno::ENOENT, src_path.to_s unless RoundhouseZipIO.readable?(src_path.to_s)
      remove(name)
      add(name, src_path)
    end

    def extract(name, entry_path = nil, destination_directory: ".", &block)
      entry = get_entry(name)
      entry.extract(entry_path, destination_directory: destination_directory, &block)
    end

    def extract_all(destination_directory = ".", &block)
      all = entries
      (all.select { |entry| entry.directory? } + all.reject { |entry| entry.directory? }).each do |entry|
        if entry.symlink?
          warn "WARNING: skipped symlink '#{entry.name}' during extract_all."
        else
          entry.extract(entry.name, destination_directory: destination_directory, create_parent_directories: true, &block)
        end
      end
      self
    end

    def commit_required?
      @create || @dirty || @entries.any? { |entry| entry.dirty? }
    end

    def commit
      return nil if @buffered || !commit_required?
      RoundhouseZipIO.replace(@name, archive_bytes, @mode)
      load(nil)
      nil
    end

    def close
      commit
    end

    def write_buffer(io = nil)
      target = io.nil? ? BufferIO.new : io
      return target unless commit_required?
      target.rewind
      target.write(archive_bytes)
      target
    end

    def self.each_entry(buf)
      total = buf.bytesize
      raise Error, "Zip end of central directory signature not found" if total < 22
      pos = total - 22
      stop = pos > 65_535 ? pos - 65_535 : 0
      pos -= 1 while pos >= stop && Binary.u32(buf, pos) != EOCD_SIG
      raise Error, "Zip end of central directory signature not found" if pos < stop

      count = Binary.u16(buf, pos + 10)
      offset = Binary.u32(buf, pos + 16)
      # A ZIP64 locator, just before, names the record that has the wide ones.
      if pos >= 20 && Binary.u32(buf, pos - 20) == 0x07064B50
        wide = Binary.u64(buf, pos - 12)
        if wide + 56 <= pos && Binary.u32(buf, wide) == 0x06064B50
          count = Binary.u64(buf, wide + 32)
          offset = Binary.u64(buf, wide + 48)
        end
      end
      comment_size = Binary.u16(buf, pos + 20)
      cur = offset
      i = 0
      while i < count
        if cur + 46 > total
          raise Error, "Premature end of file. Not enough data for zip cdir entry header"
        end
        raise Error, "Zip local header magic not found at location '#{cur}'" if Binary.u32(buf, cur) != CD_SIG
        name_size = Binary.u16(buf, cur + 28)
        extra_size = Binary.u16(buf, cur + 30)
        note_size = Binary.u16(buf, cur + 32)
        raise Error, "Truncated cdir zip entry header" if cur + 46 + name_size + extra_size + note_size > total
        name = buf.byteslice(cur + 46, name_size).to_s.b.tr("\\", "/").force_encoding("UTF-8")
        extra = buf.byteslice(cur + 46 + name_size, extra_size).to_s
        note = buf.byteslice(cur + 46 + name_size + extra_size, note_size).to_s.dup.force_encoding("UTF-8")
        stored = Binary.u32(buf, cur + 20)
        size = Binary.u32(buf, cur + 24)
        local = Binary.u32(buf, cur + 42)
        if size == 0xFFFFFFFF || stored == 0xFFFFFFFF || local == 0xFFFFFFFF
          at = zip64_at(extra)
          if at >= 0
            if size == 0xFFFFFFFF
              size = Binary.u64(extra, at)
              at += 8
            end
            if stored == 0xFFFFFFFF
              stored = Binary.u64(extra, at)
              at += 8
            end
            local = Binary.u64(extra, at) if local == 0xFFFFFFFF
          end
        end
        # Not by `new` with the name: one that starts with a slash is read all the same.
        entry = Entry.new("", name.end_with?("/") ? "x/" : "x")
        entry.name = name
        yield(entry.read_from(
          buf, Binary.u16(buf, cur + 10), Binary.u32(buf, cur + 16), stored, size, local, Binary.u16(buf, cur + 4),
          Binary.u32(buf, cur + 38), Binary.u16(buf, cur + 8), Binary.u16(buf, cur + 14), Binary.u16(buf, cur + 12), extra, note
        ))
        cur += 46 + name_size + extra_size + note_size
        i += 1
      end
      buf.byteslice(pos + 22, comment_size).to_s.dup.force_encoding("UTF-8")
    end

    # Past the field's own header, or -1.
    def self.zip64_at(extra)
      at = 0
      while at + 4 <= extra.bytesize
        return at + 4 if Binary.u16(extra, at) == 1
        at += 4 + Binary.u16(extra, at + 2)
      end
      -1
    end

    private

    def load(bytes)
      data = ""
      if bytes.nil?
        size = RoundhouseZipIO.size(@name)
        if size > 0
          data = RoundhouseZipIO.read_bytes(@name)
          @mode = RoundhouseZipIO.mode(@name)
        elsif !@create
          raise Error, "File #{@name} has zero size. Did you mean to pass the create flag?" if size == 0
          raise Error, "File #{@name} not found"
        end
      else
        data = bytes.b
      end
      return if data.empty?
      @create = false
      @entries = []
      @comment = Zip::File.each_entry(data) { |entry| put(entry) }
      @dirty = false
    end

    def key_of(name)
      key = name.chomp("/")
      Zip.case_insensitive_match ? key.downcase : key
    end

    # In the place of one of its name, as a Hash keeps it.
    def put(entry)
      @dirty = true
      key = key_of(entry.name)
      at = @entries.index { |other| key_of(other.name) == key }
      if at.nil?
        @entries << entry
      else
        @entries[at] = entry
      end
    end

    def refuse_existing(name, doing)
      return if find_entry(name).nil?
      goes_on = block_given? ? yield : Zip.continue_on_exists_proc
      raise EntryExistsError.new(doing, name) unless goes_on
      remove(name)
    end

    def add_folder(head, folder, depth, max_depth, &block)
      RoundhouseZipIO.children(folder).each do |child|
        path = folder + "/" + child
        if RoundhouseZipIO.symlink?(path)
          warn "WARNING: skipped symlink '#{path}' while adding directory contents."
        elsif RoundhouseZipIO.directory?(path)
          add(head + child + "/", path, &block)
          if depth < max_depth
            add_folder(head + child + "/", path, depth + 1, max_depth, &block)
          else
            warn "WARNING: max_depth (#{max_depth}) reached, not descending into '#{path}'."
          end
        else
          add(head + child, path, &block)
        end
      end
    end

    def archive_bytes
      buffer = BufferIO.new
      out = OutputStream.new(buffer, stream: true)
      entries.each { |entry| out.copy_entry(entry) }
      out.comment = @comment
      out.close
      buffer.string
    end
  end

  class InputStream
    def self.open(filename_or_io, from = 0, offset: 0)
      io = new(filename_or_io, offset: offset + from)
      return io unless block_given?
      begin
        yield(io)
      ensure
        io.close
      end
    end

    def self.open_buffer(io_or_string, from = 0, offset: 0)
      buf = io_or_string.is_a?(String) ? BufferIO.new(io_or_string) : io_or_string
      io = new(buf, offset: offset + from)
      return io unless block_given?
      begin
        yield(io)
      ensure
        io.close
      end
    end

    def initialize(context, from = 0, offset: 0)
      @closed = false
      @index = 0
      @current_stream = nil
      raw = if context.is_a?(BufferIO)
        context.string.dup.b
      elsif context.is_a?(String)
        RoundhouseZipIO.read_bytes(context).to_s.b
      else
        context.rewind
        context.read.to_s.b
      end
      off = offset.to_i + from
      raw = raw.byteslice(off, raw.bytesize - off).to_s if off > 0 && off < raw.bytesize
      @entries = []
      Zip::File.each_entry(raw) { |entry| @entries << entry }
    end

    def get_next_entry
      raise Zip::Error, "input stream is closed" if @closed
      @current_stream.close unless @current_stream.nil?
      @current_stream = nil
      return nil if @index >= @entries.length
      entry = @entries[@index]
      @index += 1
      @current_stream = entry.get_input_stream
      entry
    end

    def read(length = nil)
      return length.nil? ? "" : nil if @closed || @current_stream.nil?
      @current_stream.read(length)
    end

    def sysread(length = nil)
      read(length)
    end

    def gets(separator = "\n", limit = nil, chomp: false)
      return nil if @closed || @current_stream.nil?
      @current_stream.gets(separator, limit, chomp: chomp)
    end

    def readlines(separator = "\n", chomp: false)
      return [] if @closed || @current_stream.nil?
      @current_stream.readlines(separator, chomp: chomp)
    end

    def each_line(&block)
      readlines.each(&block)
      self
    end

    def eof?
      return true if @closed || @current_stream.nil?
      @current_stream.eof?
    end

    # To the start of the entry being read.
    def rewind
      @current_stream.rewind unless @current_stream.nil?
      0
    end

    def close
      @current_stream.close unless @current_stream.nil?
      @current_stream = nil
      @closed = true
      nil
    end

    def closed?
      @closed
    end
  end

  class OutputStream
    MAX_NON_ZIP64_ENTRIES = 0xFFFE

    attr_reader :comment

    def self.open(path)
      os = new(path)
      return os unless block_given?
      begin
        yield(os)
      ensure
        os.close
      end
    end

    # Left at its end, as the gem leaves it.
    def self.write_buffer(io = nil)
      target = io.nil? ? BufferIO.new : io
      os = new(target, stream: true)
      yield(os)
      os.close
      target
    end

    def initialize(path, stream: false)
      if stream
        @path = ""
        @io = path
        @io.rewind
        @owns_io = false
      else
        @path = path.to_s
        @io = RoundhouseZipIO.open_write(@path)
        @owns_io = true
      end
      @comment = ""
      @offset = 0
      @records = []
      @names = []
      @current = nil
      @current_chunks = []
      @closed = false
    end

    def comment=(value)
      @comment = value.to_s
    end

    def put_next_entry(entry_name, comment = "", extra = nil, compression_method = Entry::DEFLATED, level = nil)
      raise Error, "zip stream is closed" if @closed
      flush_current_entry
      entry = entry_name.is_a?(Entry) ? entry_name : Entry.new(@path, entry_name.to_s, comment: comment, compression_method: compression_method, compression_level: level)
      if entry.compression_method != Entry::STORED && entry.compression_method != Entry::DEFLATED
        raise CompressionMethodError.new(entry.compression_method)
      end
      if @records.length >= MAX_NON_ZIP64_ENTRIES
        raise Error, "ZIP64 archives (>=65535 entries) are not supported by OutputStream"
      end
      @current = entry
      @current_chunks = []
      entry
    end

    # An entry of a `Zip::File`, with its content.
    def copy_entry(entry)
      if entry.raw?
        flush_current_entry
        record(entry, entry.raw_content, entry.stored_method, entry.size, entry.crc)
      else
        put_next_entry(entry)
        entry.get_input_stream { |io| write(io.read.to_s) } unless entry.directory?
      end
    end

    def write(chunk)
      raise IOError, "closed stream" if @closed || @current.nil?
      s = chunk.to_s.dup.b
      @current_chunks << s unless s.empty?
      s.bytesize
    end

    def <<(chunk)
      write(chunk)
      self
    end

    def print(*values)
      values.each { |value| write(value.to_s) }
      nil
    end

    def puts(*values)
      write("\n") if values.empty?
      values.flatten.each do |value|
        text = value.to_s
        write(text)
        write("\n") unless text.end_with?("\n")
      end
      nil
    end

    def printf(pattern, *values)
      write(format(pattern, *values))
      nil
    end

    def putc(value)
      write(value.is_a?(Integer) ? value.chr : value.to_s)
      value
    end

    def close
      return nil if @closed
      begin
        flush_current_entry
        write_central_directory
      ensure
        @closed = true
        @io.close if @owns_io
      end
      nil
    end

    def close_buffer
      close
      @io
    end

    private

    def flush_current_entry
      entry = @current
      return if entry.nil?
      plain = @current_chunks.join
      method = entry.compression_method
      bytes = method == Entry::STORED ? plain : Binary.deflate(plain, entry.compression_level)
      record(entry, bytes, method, plain.bytesize, Zlib.crc32(plain, 0) & 0xFFFFFFFF)
      @current = nil
      @current_chunks = []
    end

    def record(entry, bytes, method, size, crc)
      if @offset >= 0xFFFFFFFF || bytes.bytesize >= 0xFFFFFFFF || size >= 0xFFFFFFFF
        raise Error, "ZIP64 archives (>=4 GiB) are not supported by OutputStream"
      end
      @offset += entry.write_local(@io, @offset, bytes, method, size, crc)
      header = entry.central_header
      key = entry.name.chomp("/")
      at = @names.index(key)
      if at.nil?
        @names << key
        @records << header
      else
        @records[at] = header
      end
    end

    def write_central_directory
      raise Error, "ZIP64 archives (>=4 GiB central directory offset) are not supported by OutputStream" if @offset >= 0xFFFFFFFF
      size = 0
      @records.each do |header|
        @io.write(header)
        size += header.bytesize
      end
      eocd = +"".b
      eocd << Binary.pack_u32(0x06054B50)
      eocd << Binary.pack_u16(0)
      eocd << Binary.pack_u16(0)
      eocd << Binary.pack_u16(@records.length)
      eocd << Binary.pack_u16(@records.length)
      eocd << Binary.pack_u32(size)
      eocd << Binary.pack_u32(@offset)
      eocd << Binary.pack_u16(@comment.bytesize)
      eocd << @comment.b
      @io.write(eocd)
    end
  end
end
