# frozen_string_literal: true
# WebMock 3.41 for a target with no gem to load: `Net::HTTP#request` asks `HttpStub.answer` before it opens a socket.
require "json"
require "pathname"
require "stringio"

module WebMock
  class NetConnectNotAllowedError < Exception
  end

  # A query or form body's text and the values it names, `a[]` and `a[b]` included.
  module Values
    def self.decode(text)
      URI.decode_www_form_component(text)
    end

    def self.parse(text)
      out = {}
      return out if text.nil?
      text.split("&").each do |pair|
        next if pair == ""
        at = pair.index("=")
        name = decode(at.nil? ? pair : pair[0, at].to_s)
        value = at.nil? ? nil : decode(pair[(at + 1)..-1].to_s)
        first = name.index("[")
        if first.nil? || first == 0
          out[name] = value
        else
          keys = [name[0, first].to_s]
          name[first..-1].to_s.scan(/\[([^\]]*)\]/) { |found| keys.push(found[0].to_s) }
          store(out, keys, 0, value)
        end
      end
      out
    end

    def self.store(into, keys, at, value)
      key = keys[at]
      if at == keys.length - 1
        into[key] = value
      elsif keys[at + 1] == ""
        list = into[key]
        unless list.is_a?(Array)
          list = []
          into[key] = list
        end
        if at + 2 == keys.length
          list.push(value)
        else
          last = list.last
          if !last.is_a?(Hash) || last.key?(keys[at + 2])
            last = {}
            list.push(last)
          end
          store(last, keys, at + 2, value)
        end
      else
        inner = into[key]
        unless inner.is_a?(Hash)
          inner = {}
          into[key] = inner
        end
        store(inner, keys, at + 1, value)
      end
      nil
    end

    def self.stringify_keys(value)
      if value.is_a?(Hash)
        out = {}
        value.each { |k, v| out[k.to_s] = stringify_keys(v) }
        out
      elsif value.is_a?(Array)
        value.map { |v| stringify_keys(v) }
      else
        value
      end
    end

    # The gem sorts the query of a URI written out, a repeated key's values too.
    def self.sorted(value)
      if value.is_a?(Hash)
        out = {}
        value.each { |k, v| out[k] = sorted(v) }
        out
      elsif value.is_a?(Array) && value.none? { |v| v.is_a?(Hash) || v.is_a?(Array) || v.is_a?(Matchers::HashMatcher) }
        value.map { |v| v.to_s }.sort
      else
        value
      end
    end

    # `text`: what is compared came from a form or a query, where every value is text.
    def self.match?(expected, actual, text)
      if expected.is_a?(Matchers::HashMatcher)
        expected.holds?(actual, text)
      elsif expected.is_a?(Matchers::AnyArgMatcher)
        true
      elsif expected.is_a?(Hash)
        return false if !actual.is_a?(Hash) || expected.length != actual.length
        expected.all? { |k, v| actual.key?(k.to_s) && match?(v, actual[k.to_s], text) }
      elsif expected.is_a?(Array)
        return false if !actual.is_a?(Array) || expected.length != actual.length
        at = -1
        expected.all? do |v|
          at += 1
          match?(v, actual[at], text)
        end
      elsif expected.is_a?(Regexp)
        actual.is_a?(String) && expected.match?(actual)
      elsif expected.is_a?(Proc)
        expected.call(actual) ? true : false
      elsif text && (expected.is_a?(Integer) || expected.is_a?(Float) || expected == true || expected == false)
        expected.to_s == actual
      else
        expected == actual || expected === actual
      end
    end
  end

  module Matchers
    class AnyArgMatcher
    end

    class HashMatcher
      def initialize(expected, including)
        @expected = Values.stringify_keys(expected)
        @including = including
      end

      def holds?(actual, text)
        return false unless actual.is_a?(Hash)
        @expected.all? do |k, v|
          found = actual.key?(k) && Values.match?(v, actual[k], text)
          @including ? found : !found
        end
      end
    end
  end

  class RequestURI
    attr_reader :scheme, :host, :port, :path, :query, :userinfo

    def initialize(text)
      text = "http://" + text unless text.start_with?("http://") || text.start_with?("https://")
      hash = text.index("#")
      text = text[0, hash].to_s unless hash.nil?
      @scheme = text.start_with?("https") ? "https" : "http"
      rest = text[(@scheme.length + 3)..-1].to_s
      ending = rest.index(/[\/?]/)
      authority = ending.nil? ? rest : rest[0, ending].to_s
      rest = ending.nil? ? "" : rest[ending..-1].to_s
      at = authority.rindex("@")
      @userinfo = at.nil? ? "" : authority[0, at].to_s
      authority = authority[(at + 1)..-1].to_s unless at.nil?
      @port = @scheme == "https" ? 443 : 80
      colon = authority.rindex(":")
      if !colon.nil? && !authority.end_with?("]")
        given = authority[(colon + 1)..-1].to_s
        @port = given.to_i unless given == ""
        authority = authority[0, colon].to_s
      end
      @host = authority.downcase
      mark = rest.index("?")
      @path = mark.nil? ? rest : rest[0, mark].to_s
      @path = "/" if @path == ""
      @query = mark.nil? ? nil : rest[(mark + 1)..-1].to_s
    end

    def query_values
      @query.nil? ? nil : Values.parse(@query)
    end

    def request_uri
      @query.nil? ? @path : "#{@path}?#{@query}"
    end

    def to_s
      "#{@scheme}://#{@host}:#{@port}#{request_uri}"
    end

    def short
      standard = @port == (@scheme == "https" ? 443 : 80)
      "#{@scheme}://#{@host}#{standard ? "" : ":#{@port}"}#{request_uri}"
    end

    # An escaped "/" is not one between two segments.
    def plain_path
      Values.decode(@path.gsub("+", "%2B").gsub("%2F", "%252F").gsub("%2f", "%252F"))
    end

    def same_place?(other)
      @scheme == other.scheme && @userinfo == other.userinfo && @host == other.host && @port == other.port && plain_path == other.plain_path
    end

    def matches_pattern?(pattern)
      query = @query.nil? ? "" : "?" + @query.to_s.split("&").sort_by { |pair| pair.split("=")[0].to_s }.join("&")
      places = ["#{@scheme}://#{@host}:#{@port}#{@path}"]
      places.push("#{@scheme}://#{@host}#{@path}") if @port == (@scheme == "https" ? 443 : 80)
      places = places + places.map { |place| place[0, place.length - 1].to_s } if @path == "/"
      texts = places.map { |place| place + query }
      texts = texts + texts.map { |text| Values.decode(text.gsub("+", "%2B")) }
      texts = texts + texts.map { |text| text[7..-1].to_s } if @scheme == "http"
      texts.any? { |text| pattern.match?(text) }
    end
  end

  class RequestSignature
    attr_reader :method, :uri, :body, :headers

    def initialize(method, uri, body, headers)
      @method = method
      @uri = uri
      @body = body
      @headers = headers
    end

    def content_type
      (@headers["Content-Type"] || "").to_s
    end

    def json_headers?
      content_type.split(";")[0].to_s.include?("json")
    end

    def url_encoded?
      content_type.split(";")[0].to_s == "application/x-www-form-urlencoded"
    end

    def to_s
      text = "#{@method.to_s.upcase} #{@uri.short}"
      text += " with body '#{@body}'" unless @body.nil? || @body == ""
      unless @headers.empty?
        text += " with headers {" + @headers.keys.sort.map { |k| "'#{k}'=>'#{@headers[k]}'" }.join(", ") + "}"
      end
      text
    end
  end

  def self.header_name(name)
    name.to_s.tr("_", "-").split("-").map { |part| part.capitalize }.join("-")
  end

  class RequestPattern
    def initialize(method, uri, options = {})
      @method = method.to_s.downcase
      @uri = uri
      @address = uri.is_a?(Regexp) || uri.is_a?(Proc) ? nil : RequestURI.new(uri.to_s)
      @query = nil
      @query_given = false
      @body = nil
      @body_given = false
      @headers = {}
      @headers_given = false
      @block = nil
      take(options)
    end

    def with(options = {}, &block)
      raise ArgumentError, "#with method invoked with no arguments. Either options hash or block must be specified. Created a block with do..end? Try creating it with curly braces {} instead." if options.empty? && block.nil?
      take(options)
      @block = block unless block.nil?
      self
    end

    def take(options)
      headers = {}
      options.each do |key, value|
        case key.to_s
        when "body"
          @body = value.is_a?(Hash) || value.is_a?(Array) ? Values.stringify_keys(value) : value
          @body_given = true
        when "query"
          take_query(value)
        when "headers"
          @headers_given = true
          @headers = {}
          value.each { |name, given| headers[WebMock.header_name(name)] = given } unless value.nil?
        when "basic_auth"
          @headers_given = true
          @headers = {}
          headers["Authorization"] = "Basic " + [value[0].to_s + ":" + value[1].to_s].pack("m0")
        else
          raise ArgumentError, "Unknown key: #{key.to_s.inspect}. Valid keys are: \"body\", \"headers\", \"query\", \"basic_auth\""
        end
      end
      headers.each { |name, given| @headers[name] = given }
      nil
    end

    def take_query(value)
      if value.is_a?(Hash) || value.is_a?(String)
        given = value.is_a?(String) ? Values.parse(value) : Values.stringify_keys(value)
        @query = {} unless @query_given && @query.is_a?(Hash)
        @address.query_values.each { |k, v| @query[k] = v } unless @address.nil? || @address.query.nil?
        given.each { |k, v| @query[k] = v }
      elsif value == :any
        @query = Matchers::AnyArgMatcher.new
      else
        @query = value
      end
      @query_given = true
      nil
    end

    def matches?(request)
      return false unless @method == "any" || @method == request.method.to_s
      return false unless uri_matches?(request.uri)
      return false if @body_given && !body_matches?(request)
      return false if @headers_given && !headers_match?(request.headers)
      @block.nil? || (@block.call(request) ? true : false)
    end

    def uri_matches?(uri)
      pattern = @uri
      if pattern.is_a?(Regexp)
        return false unless uri.matches_pattern?(pattern)
      elsif pattern.is_a?(Proc)
        return false unless pattern.call(uri)
      else
        return false unless @address.same_place?(uri)
        return Values.sorted(Values.parse(@address.query)) == Values.sorted(Values.parse(uri.query)) unless @query_given
        return true if @query.is_a?(Hash) && Values.match?(Values.sorted(@query), Values.sorted(Values.parse(uri.query)), true)
      end
      return true if !@query_given || @query.nil?
      Values.match?(@query, Values.parse(uri.query), true)
    end

    def body_matches?(request)
      given = @body
      body = request.body
      if given.is_a?(Hash) || given.is_a?(Array) || given.is_a?(Matchers::HashMatcher)
        return true if given.is_a?(Hash) && given.empty?
        return false if body.nil?
        if request.json_headers?
          begin
            parsed = JSON.parse(body)
          rescue JSON::ParserError
            return false
          end
          Values.match?(given, parsed, false)
        elsif request.content_type.include?("xml")
          raise NotImplementedError, "WebMock: an XML body is not read against a Hash on this target"
        else
          Values.match?(given, Values.parse(body), true)
        end
      elsif given.nil? || given == ""
        body.nil? || body == ""
      else
        Values.match?(given, body, false)
      end
    end

    def headers_match?(headers)
      return headers.empty? if @headers.empty?
      @headers.all? do |name, given|
        next false unless headers.key?(name)
        if given.is_a?(Regexp)
          given.match?(headers[name].to_s)
        elsif given.is_a?(Array)
          given.map { |v| v.to_s }.sort.join(", ") == headers[name].to_s.split(", ").sort.join(", ")
        else
          given.to_s == headers[name]
        end
      end
    end

    def to_s
      place = @address.nil? ? @uri.inspect : @address.short
      "#{@method.upcase} #{place}"
    end
  end

  class Response
    class InvalidBody < StandardError
    end

    attr_reader :status, :message, :body, :headers

    def initialize(options)
      @status = 200
      @message = ""
      @body = ""
      @headers = {}
      @exception = nil
      @timeout = false
      if options.is_a?(Hash)
        options.each { |key, value| take(key.to_s, value) }
      elsif options.is_a?(String)
        take_raw(options)
      elsif !options.nil?
        take_raw(options.read.to_s)
      end
    end

    def take(key, value)
      case key
      when "status"
        if value.is_a?(Array)
          @status = value[0].to_i
          @message = value[1].to_s
        elsif !value.nil?
          @status = value.to_i
        end
      when "body"
        @body = text_of(value)
      when "headers"
        unless value.nil?
          value.each { |name, given| @headers[name.to_s.tr("_", "-").downcase] = given.is_a?(Array) ? given.map { |v| v.to_s } : [given.to_s] }
        end
      when "exception"
        @exception = value
      when "should_timeout"
        @timeout = value ? true : false
      else
        raise ArgumentError, "Unknown key: #{key.inspect}. Valid keys are: \"headers\", \"status\", \"body\", \"exception\", \"should_timeout\""
      end
      nil
    end

    def text_of(value)
      return "" if value.nil?
      return value if value.is_a?(String)
      return value.read.to_s if value.is_a?(Pathname) || value.is_a?(File) || value.is_a?(StringIO)
      raise InvalidBody, "must be one of: [Proc, IO, Pathname, String, Array], but you've used a #{value.class}. Please convert it by calling .to_json .to_xml, or otherwise convert it to a string." if value.is_a?(Hash)
      raise InvalidBody, "must be one of: [Proc, IO, Pathname, String, Array]. '#{value.class}' given."
    end

    # What `curl -is` prints.
    def take_raw(text)
      text = text.gsub("\r\n", "\n")
      ending = text.index("\n\n")
      head = ending.nil? ? text : text[0, ending].to_s
      @body = ending.nil? ? "" : text[(ending + 2)..-1].to_s
      lines = head.split("\n")
      first = lines.shift.to_s.split(" ", 3)
      @status = first[1].to_i
      @message = first[2].to_s
      lines.each do |line|
        colon = line.index(":")
        next if colon.nil?
        name = line[0, colon].to_s.downcase
        value = line[(colon + 1)..-1].to_s.strip
        @headers[name] = @headers.key?(name) ? @headers[name] + [value] : [value]
      end
      nil
    end

    def raise_if_any
      raise Net::OpenTimeout, "execution expired" if @timeout
      given = @exception
      return nil if given.nil?
      raise given if given.is_a?(Exception)
      raise StandardError, given if given.is_a?(String)
      raise given.new("Exception from WebMock")
    end
  end

  # Responses given together, and how many times over.
  class ResponsesSequence
    def initialize(responses)
      @responses = responses
      @repeat = 1
      @position = 0
    end

    def add_times(count)
      @repeat += count
    end

    def end?
      @repeat == 0
    end

    def next_response
      return @responses[-1] if @repeat == 0
      response = @responses[@position]
      if @position == @responses.length - 1
        @position = 0
        @repeat -= 1
      else
        @position += 1
      end
      response
    end
  end

  class RequestStub
    attr_reader :request_pattern

    def initialize(method, uri)
      @request_pattern = RequestPattern.new(method, uri)
      @sequences = []
    end

    def with(options = {}, &block)
      @request_pattern.with(options, &block)
      self
    end

    def add_responses(given)
      @sequences.push(ResponsesSequence.new(given.map { |one| read_once(one) }))
      self
    end

    # A file answers each request, and its second read is empty.
    def read_once(given)
      return given if given.nil? || given.is_a?(Proc) || given.is_a?(String)
      return given.read.to_s unless given.is_a?(Hash)
      out = {}
      given.each { |key, value| out[key.to_s] = key.to_s == "body" && (value.is_a?(File) || value.is_a?(StringIO)) ? value.read.to_s : value }
      out
    end

    def to_return(*responses, &block)
      return add_responses([block]) unless block.nil?
      add_responses(responses.flatten)
    end

    def and_return(*responses, &block)
      to_return(*responses, &block)
    end

    def to_return_json(*responses)
      add_responses(responses.flatten.map { |given| json_response(given) })
    end

    def json_response(given)
      out = { "headers" => { "Content-Type" => "application/json" } }
      given.each do |key, value|
        if key.to_s == "headers"
          value.each { |name, header| out["headers"][WebMock.header_name(name)] = header } unless value.nil?
        elsif key.to_s == "body"
          out["body"] = value.is_a?(String) || value.is_a?(Proc) ? value : JSON.generate(value)
        else
          out[key.to_s] = value
        end
      end
      out
    end

    def to_raise(*exceptions)
      add_responses(exceptions.flatten.map { |e| { "exception" => e } })
    end

    def and_raise(*exceptions)
      to_raise(*exceptions)
    end

    def to_timeout
      add_responses([{ "should_timeout" => true }])
    end

    def and_timeout
      to_timeout
    end

    def then
      self
    end

    def times(number)
      raise "times(N) accepts integers >= 1 only" if !number.is_a?(Integer) || number < 1
      raise "Invalid WebMock stub declaration. times(N) can be declared only after response declaration." if @sequences.empty?
      @sequences[-1].add_times(number - 1)
      self
    end

    def response(request)
      return Response.new(nil) if @sequences.empty?
      @sequences.shift if @sequences.length > 1 && @sequences[0].end?
      evaluate(@sequences[0].next_response, request)
    end

    def evaluate(given, request)
      given = given.call(request) if given.is_a?(Proc)
      if given.is_a?(Hash) && given.any? { |_, value| value.is_a?(Proc) }
        out = {}
        given.each { |key, value| out[key.to_s] = value.is_a?(Proc) ? value.call(request) : value }
        given = out
      end
      Response.new(given)
    end

    def matches?(request)
      @request_pattern.matches?(request)
    end

    def to_s
      @request_pattern.to_s
    end
  end

  class RequestExecutionVerifier
    def initialize(request_pattern = nil, times = nil, at_least = nil, at_most = nil)
      @request_pattern = request_pattern
      @times = times
      @at_least = at_least
      @at_most = at_most
    end

    def matches?
      found = WebMock.times_executed(@request_pattern)
      if !@at_least.nil?
        found >= @at_least
      elsif !@at_most.nil?
        found <= @at_most
      else
        found == (@times.nil? ? 1 : @times)
      end
    end

    def does_not_match?
      found = WebMock.times_executed(@request_pattern)
      @times.nil? ? found == 0 : found != @times
    end

    def failure_message(negated = false)
      wanted = @times
      wanted = 1 if wanted.nil? && !negated
      phrase = "#{count(wanted)} " unless wanted.nil?
      phrase = "at most #{count(@at_most)} " unless @at_most.nil?
      phrase = "at least #{count(@at_least)} " unless @at_least.nil?
      "The request #{@request_pattern} #{negated ? "was not" : "was"} expected to execute #{phrase}but it executed #{count(WebMock.times_executed(@request_pattern))}"
    end

    def count(number)
      "#{number} time#{number == 1 ? "" : "s"}"
    end
  end

  module API
    def stub_request(method, uri)
      WebMock.stub_request(method, uri)
    end

    def stub_http_request(method, uri)
      WebMock.stub_request(method, uri)
    end

    def a_request(method, uri)
      RequestPattern.new(method, uri)
    end

    def hash_including(*args)
      Matchers::HashMatcher.new(WebMock.lonely_keys(args), true)
    end

    def hash_excluding(*args)
      Matchers::HashMatcher.new(WebMock.lonely_keys(args), false)
    end

    def assert_requested(asked, uri = nil, options = nil, &block)
      WebMock.verify(asked, uri, options, block, true)
    end

    def assert_not_requested(asked, uri = nil, options = nil, &block)
      WebMock.verify(asked, uri, options, block, false)
    end

    def refute_requested(asked, uri = nil, options = nil, &block)
      WebMock.verify(asked, uri, options, block, false)
    end

    def remove_request_stub(stub)
      WebMock.remove_request_stub(stub)
    end

    def reset_executed_requests!
      WebMock.reset_executed_requests!
    end
  end

  STUBS = []
  REQUESTS = []
  # [interception off, any real connection allowed, localhost allowed, the hosts allowed]
  SETTINGS = [false, false, false, nil]

  def self.stub_request(method, uri)
    stub = RequestStub.new(method, uri)
    STUBS.unshift(stub)
    stub
  end

  def self.stub_http_request(method, uri)
    stub_request(method, uri)
  end

  def self.a_request(method, uri)
    RequestPattern.new(method, uri)
  end

  def self.request(method, uri)
    RequestPattern.new(method, uri)
  end

  def self.lonely_keys(args)
    out = {}
    args.each do |arg|
      if arg.is_a?(Hash)
        arg.each { |k, v| out[k] = v }
      else
        out[arg] = Matchers::AnyArgMatcher.new
      end
    end
    out
  end

  def self.verify(asked, uri, options, block, wanted)
    times = nil
    at_least = nil
    at_most = nil
    conditions = {}
    given = uri.is_a?(Hash) ? uri : options
    unless given.nil?
      given.each do |key, value|
        case key.to_s
        when "times" then times = value
        when "at_least_times" then at_least = value
        when "at_most_times" then at_most = value
        else conditions[key] = value
        end
      end
    end
    if asked.is_a?(RequestStub)
      pattern = asked.request_pattern
    else
      pattern = RequestPattern.new(asked, uri, conditions)
      pattern.with({}, &block) unless block.nil?
    end
    verifier = RequestExecutionVerifier.new(pattern, times, at_least, at_most)
    held = wanted ? verifier.matches? : verifier.does_not_match?
    raise verifier.failure_message(!wanted) unless held
    nil
  end

  def self.times_executed(pattern)
    REQUESTS.count { |request| pattern.matches?(request) }
  end

  def self.remove_request_stub(stub)
    raise "Request stub \n\n #{stub} \n\n is not registered." if STUBS.delete(stub).nil?
    stub
  end

  def self.reset!
    STUBS.clear
    REQUESTS.clear
    nil
  end

  def self.reset_executed_requests!
    REQUESTS.clear
    nil
  end

  def self.disable!(options = {})
    SETTINGS[0] = true
    nil
  end

  def self.enable!(options = {})
    SETTINGS[0] = false
    nil
  end

  def self.allow_net_connect!(options = {}, &block)
    return with_settings(block) { allow_net_connect!(options) } unless block.nil?
    SETTINGS[1] = true
    nil
  end

  def self.enable_net_connect!(options = {}, &block)
    allow_net_connect!(options, &block)
  end

  def self.disable_net_connect!(options = {}, &block)
    return with_settings(block) { disable_net_connect!(options) } unless block.nil?
    SETTINGS[1] = false
    SETTINGS[2] = options[:allow_localhost] ? true : false
    SETTINGS[3] = options[:allow]
    nil
  end

  def self.with_settings(block)
    any = SETTINGS[1]
    localhost = SETTINGS[2]
    hosts = SETTINGS[3]
    begin
      yield
      block.call
    ensure
      SETTINGS[1] = any
      SETTINGS[2] = localhost
      SETTINGS[3] = hosts
    end
  end

  def self.net_connect_allowed?(uri = nil)
    return SETTINGS[1] ? true : false if uri.nil? || SETTINGS[1]
    uri = RequestURI.new(uri) if uri.is_a?(String)
    return true if SETTINGS[2] && ["localhost", "127.0.0.1", "0.0.0.0", "[::1]"].include?(uri.host)
    allowed?(SETTINGS[3], uri)
  end

  def self.allowed?(allowed, uri)
    if allowed.is_a?(Array)
      allowed.any? { |one| allowed?(one, uri) }
    elsif allowed.is_a?(Regexp)
      allowed.match?(uri.to_s) || allowed.match?(uri.short)
    elsif allowed.is_a?(Proc)
      allowed.call(uri) ? true : false
    elsif allowed.is_a?(String)
      if allowed.include?("://")
        one = RequestURI.new(allowed)
        return one.short == uri.short unless one.request_uri == "/" && !allowed.end_with?("/")
        return one.scheme == uri.scheme && one.host == uri.host && one.port == uri.port
      end
      allowed.downcase == uri.host || allowed.downcase == "#{uri.host}:#{uri.port}"
    else
      false
    end
  end

  # nil where the request goes to the network.
  def self.response_to(request)
    return nil if SETTINGS[0]
    REQUESTS.push(request)
    stub = STUBS.find { |one| one.matches?(request) }
    unless stub.nil?
      response = stub.response(request)
      response.raise_if_any
      return response
    end
    return nil if net_connect_allowed?(request.uri)
    raise NetConnectNotAllowedError, "Real HTTP connections are disabled. Unregistered request: #{request}"
  end
end
