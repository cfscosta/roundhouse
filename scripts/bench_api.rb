# JSON parity and keep-alive samples for scripts/bench-paired. All cases
# must pass before the first timed read. Credentials stay out of reports.
module PairedBench
  class ApiCases
    def initialize(opts)
      require 'bigdecimal'
      @opts = opts
      @dir = File.dirname(opts.fetch(:api_cases))
      @cases = JSON.parse(File.read(opts[:api_cases]))
      raise Error, 'expected a nonempty array of API cases' unless @cases.is_a?(Array) && !@cases.empty?

      @servers = %w[reference target].to_h do |side|
        uri = URI(opts.fetch(side.to_sym))
        unless uri.scheme == 'http' && %w[127.0.0.1 localhost ::1].include?(uri.hostname) &&
               ['', '/'].include?(uri.path) && !uri.userinfo && !uri.query && !uri.fragment
          raise Error, "expected a local HTTP server for #{side}"
        end
        http = Net::HTTP.new(uri.hostname, uri.port, nil)
        http.open_timeout = 5
        http.read_timeout = 30
        http.max_retries = 0
        [side, http]
      end
      @cases.each do |c|
        raise Error, 'invalid API case' unless c.is_a?(Hash) && c['path'].is_a?(String) &&
          c['path'].match?(%r{\A/(?!/)[^\s?#]*\z}) &&
          (c.keys - %w[name path method query headers_env json uploads fields status keys]).empty?
        %w[query headers_env fields uploads].each do |key|
          raise Error, "#{key} must be an object" unless c.fetch(key, {}).is_a?(Hash)
        end
        unless label(c).is_a?(String) && !label(c).empty? && c.fetch('keys', []).is_a?(Array)
          raise Error, 'expected a case name and an array of required keys'
        end
        method = c.fetch('method', 'GET')
        unless method == 'GET' || (opts[:verify_only] && %w[POST PUT PATCH DELETE].include?(method))
          raise Error, 'only GET can be timed, use --verify-only for writes'
        end
        if (c.key?('json') && (c.key?('uploads') || c.key?('fields'))) ||
           (method == 'GET' && (c.keys & %w[json fields uploads]).any?)
          raise Error, 'choose one body format for a write request'
        end
        raise Error, 'expected a success status' unless (200..299).cover?(c.fetch('status', 200))
        if c['status'] == 204 && !c.fetch('keys', []).empty?
          raise Error, 'a response with status 204 cannot require JSON keys'
        end
        c.fetch('headers_env', {}).each do |name, key|
          unless name.match?(/\A[a-z0-9-]+\z/i) && key.is_a?(String) && !ENV.fetch(key).empty?
            raise Error, 'expected a header name and a nonempty environment variable'
          end
        end
        c.fetch('uploads', {}).each_value do |file|
          raise Error, 'upload fixture is missing' unless file.is_a?(String) && File.file?(File.expand_path(file, @dir))
        end
      end
      names = @cases.map { |c| label(c) }
      raise Error, 'use unique names for repeated API paths' unless names.uniq == names
    rescue URI::InvalidURIError
      raise Error, 'invalid API server URL'
    end

    def label(c)
      c.fetch('name', c['path'])
    end

    def run(log)
      @servers.each_value(&:start)
      verified = @cases.map do |c|
        reference, = request('reference', c)
        check('target', c, reference)
        log.puts "#{label(c)}: JSON matched"
        [c, reference]
      end
      return if @opts[:verify_only]

      verified.map do |c, reference|
        statuses = @servers.transform_values { c.fetch('status', 200) }
        PairedBench.measure_pairs(label(c), statuses, @opts, log) do |side|
          count = 0
          elapsed = 0.0
          until elapsed >= @opts[:sample_sec]
            elapsed += check(side, c, reference)
            count += 1
          end
          1_000_000.0 * elapsed / count
        end
      end
    rescue SystemCallError, IOError, Timeout::Error, SocketError => e
      raise Error, "API request failed (#{e.class})"
    ensure
      @servers.each_value { |server| server.finish if server.started? }
    end

    private

    def check(side, c, expected)
      actual, elapsed = request(side, c)
      raise Error, "#{label(c)}: #{side} JSON differs from reference" unless same_json?(actual, expected)
      elapsed
    end

    # BigDecimal#eql? can accept an Integer while Integer#eql? rejects
    # a BigDecimal. Preserve the integer/decimal distinction at every depth.
    def same_json?(actual, expected)
      return false unless actual.class == expected.class

      case actual
      when Hash
        actual.size == expected.size && actual.all? do |key, value|
          expected.key?(key) && same_json?(value, expected[key])
        end
      when Array
        actual.size == expected.size && actual.each_index.all? { |i| same_json?(actual[i], expected[i]) }
      else
        actual.eql?(expected)
      end
    end

    def request(side, c)
      query = URI.encode_www_form(c.fetch('query', {}))
      path = query.empty? ? c['path'] : "#{c['path']}?#{query}"
      method = c.fetch('method', 'GET')
      req = Net::HTTPGenericRequest.new(method, method != 'GET', true, path, 'Accept' => 'application/json')
      c.fetch('headers_env', {}).each { |name, key| req[name] = ENV.fetch(key) }
      files = []
      if c.key?('json')
        req['Content-Type'] = 'application/json'
        req.body = JSON.generate(c['json'])
      elsif c.key?('uploads') || c.key?('fields')
        fields = c.fetch('fields', {}).to_a
        c.fetch('uploads', {}).each do |name, file|
          files << File.open(File.expand_path(file, @dir), 'rb')
          fields << [name, files.last]
        end
        req.set_form(fields, 'multipart/form-data')
      end
      start = Process.clock_gettime(Process::CLOCK_MONOTONIC)
      response = @servers.fetch(side).request(req)
      elapsed = Process.clock_gettime(Process::CLOCK_MONOTONIC) - start
      unless response.code.to_i == c.fetch('status', 200)
        raise Error, "#{label(c)}: #{side} answered #{response.code}"
      end
      return [nil, elapsed] if response.code == '204'
      unless response.content_type&.match?(%r{\Aapplication/(?:[\w.-]+\+)?json\z}i)
        raise Error, "#{label(c)}: #{side} did not return JSON"
      end
      body = JSON.parse(response.body, decimal_class: BigDecimal)
      if c.key?('keys') && !(body.is_a?(Hash) && (c['keys'] - body.keys).empty?)
        raise Error, "#{label(c)}: #{side} missing required keys"
      end
      [body, elapsed]
    rescue JSON::ParserError
      raise Error, "#{label(c)}: malformed JSON on #{side}"
    ensure
      files&.each(&:close)
    end
  end
end
