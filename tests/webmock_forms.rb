# What a test writes on WebMock, and what WebMock 3.41.0 answers. Run over the gem (`emit_and_run::webmock_api`) and, COMPILED BY
# SPINEL, over runtime/gems/webmock (`spinel_net_http_start`).
def check(name, got, want)
  puts(got == want ? "ok #{name}" : "FAIL #{name}: #{got.inspect}")
end

X = "https://a.test/x"

def ask(url, headers = {}, body = nil, type = "application/json")
  uri = URI.parse(url)
  http = Net::HTTP.new(uri.host, uri.port)
  http.use_ssl = uri.scheme == "https"
  if body.nil?
    request = Net::HTTP::Get.new(uri.request_uri)
    headers.each { |name, value| request[name] = value }
  else
    request = Net::HTTP::Post.new(uri.request_uri)
    request["Content-Type"] = type
    request.body = body
  end
  response = http.request(request)
  "#{response.code} #{response.body}"
rescue WebMock::NetConnectNotAllowedError
  "refused"
rescue StandardError => e
  e.class.name.to_s
end

def fresh(verb = :get, url = X)
  WebMock.reset!
  stub_request(verb, url)
end

WebMock.disable_net_connect!
WebMock.reset!

check "nothing stubbed", ask(X), "refused"
fresh
check "no response named", ask(X), "200 "
fresh.to_return(status: [404, "Gone"], body: "b", headers: { content_type: "text/plain", "X-A" => 3 })
response = Net::HTTP.get_response(URI.parse(X))
check "a response", [response.code, response.message, response.body, response["Content-Type"], response["x-a"]], ["404", "Gone", "b", "text/plain", "3"]
fresh.to_return_json(body: { a: [1, nil] }, status: 201)
check "json", ask(X), "201 {\"a\":[1,null]}"
fresh.to_return { |request| { body: request.method.to_s + request.uri.path } }
check "a response from a block", ask(X), "200 get/x"
fresh(:post).to_return(body: lambda { |request| request.body.upcase })
check "a body from a lambda", ask(X, {}, "abc"), "200 ABC"
fresh.to_return({ body: "1" }, { body: "2" })
check "one after another", [ask(X), ask(X), ask(X)], ["200 1", "200 2", "200 2"]
fresh.to_return(body: "1").times(2).then.to_return(status: 500)
check "times and then", [ask(X), ask(X), ask(X)], ["200 1", "200 1", "500 "]
fresh.to_raise(ArgumentError.new("m")).then.to_raise(IOError).then.to_timeout.then.to_return(body: "ok")
check "raising", [ask(X), ask(X), ask(X), ask(X)], ["ArgumentError", "IOError", "Net::OpenTimeout", "200 ok"]
fresh.to_return(body: "first")
stub_request(:get, /a\.test/).to_return(body: "second")
check "the last one answers", ask(X), "200 second"

fresh(:get, %r{\Ahttps://a\.test/x\z})
check "a pattern", [ask(X), ask(X + "y")], ["200 ", "refused"]
fresh(:any)
check "any verb", [ask(X), ask(X, {}, "b")], ["200 ", "200 "]
fresh(:get, "https://A.test:443/x?b=2&a=1")
check "a URL written otherwise", ask(X + "?a=1&b=2"), "200 "
fresh(:get, "a.test/x")
check "no scheme", [ask("http://a.test/x"), ask(X)], ["200 ", "refused"]
fresh
check "a query not named", ask(X + "?a=1"), "refused"
fresh.with(query: { page: 2, ids: [1, 2], f: { g: "h i" } })
check "a query", [ask(X + "?f[g]=h+i&ids[]=1&ids[]=2&page=2"), ask(X + "?page=2")], ["200 ", "refused"]
fresh.with(query: hash_including({ "a" => "1" }))
check "a query's part", [ask(X + "?a=1&b=2"), ask(X + "?b=2")], ["200 ", "refused"]

fresh.with(headers: { "Accept" => "*/*", "User-Agent" => "Ruby", "Authorization" => /\ABearer/ })
check "headers", [ask(X, { "Authorization" => "Bearer t" }), ask(X)], ["200 ", "refused"]
fresh.with(headers: { x_api_key: "k" })
check "a header's name", [ask(X, { "X-API-Key" => "k" }), ask(X, { "X-API-Key" => "z" })], ["200 ", "refused"]
fresh.with(basic_auth: ["u", "p"])
check "basic auth", [ask(X, { "Authorization" => "Basic dTpw" }), ask(X)], ["200 ", "refused"]

fresh(:post).with(body: "a=1")
check "a body's text", [ask(X, {}, "a=1"), ask(X, {}, "a=2")], ["200 ", "refused"]
fresh(:post).with(body: { a: { b: [1, "x", nil] } })
check "a JSON body", [ask(X, {}, "{\"a\":{\"b\":[1,\"x\",null]}}"), ask(X, {}, "{\"a\":{\"b\":[1,\"x\",null]},\"c\":1}")], ["200 ", "refused"]
fresh(:post).with(body: { a: 1, b: { c: "d" } })
check "a form", ask(X, {}, "a=1&b[c]=d", "application/x-www-form-urlencoded"), "200 "
fresh(:post).with(body: hash_including({ a: 1 }))
check "a body's part", [ask(X, {}, "{\"a\":1,\"b\":2}"), ask(X, {}, "{\"b\":2}")], ["200 ", "refused"]
fresh(:post).with { |request| request.body == "q" && request.headers["Content-Type"] == "application/json" }
check "a block's answer", [ask(X, {}, "q"), ask(X, {}, "z")], ["200 ", "refused"]

stub = fresh.to_return(body: "1")
assert_not_requested stub
ask(X)
ask(X, { "X-A" => "1" })
assert_requested stub, times: 2
assert_requested :get, X, headers: { "X-A" => "1" }, times: 1
assert_requested :get, /a\.test/, at_least_times: 1
assert_not_requested :get, "https://a.test/y"
counted = true
begin
  assert_requested :get, X
  counted = false
rescue Exception => e
  check "a count that differs", e.message.lines.first.to_s.include?("was expected to execute 1 time but it executed 2 times"), true
end
check "one is the count not named", counted, true
check "the matchers' count", [
  WebMock::RequestExecutionVerifier.new(a_request(:get, X), 2).matches?,
  WebMock::RequestExecutionVerifier.new(a_request(:get, X).with(headers: { "X-A" => "1" })).matches?,
  WebMock::RequestExecutionVerifier.new(stub, nil, 3).matches?,
  WebMock::RequestExecutionVerifier.new(a_request(:post, X)).does_not_match?
], [true, true, false, true]
remove_request_stub(stub)
check "a stub taken back", ask(X), "refused"

WebMock.disable_net_connect!(allow: ["b.test", /c\.test/], allow_localhost: true)
check "what is let through", ["http://b.test/", "https://c.test/q", "http://localhost:3000/", X].map { |url| WebMock.net_connect_allowed?(url) ? true : false }, [true, true, true, false]
inside = WebMock.allow_net_connect! { WebMock.net_connect_allowed?(X) }
check "let through for a block", [inside, WebMock.net_connect_allowed?(X) ? true : false], [true, false]

WebMock.disable_net_connect!
fresh.with(headers: {})
check "no header at all", ask(X), "refused"
fresh(:get, "https://u:p@a.test/x")
check "a URL with a password", ask(X), "refused"
fresh(:post).with(body: "hello").to_return(body: "read")
uri = URI.parse(X)
http = Net::HTTP.new(uri.host, uri.port)
http.use_ssl = true
upload = Net::HTTP::Post.new(uri.request_uri)
upload.body_stream = StringIO.new("hello")
upload.content_length = 5
check "a streamed body", http.request(upload).body, "read"
puts "done"
