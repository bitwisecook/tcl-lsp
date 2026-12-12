# BIG-IP Ruby binding

[Manual index](../README.md) · [Source](../ruby/README.rdoc)

Put `f5-query` on PATH or pass its executable path to BigIP::Client.
Load `lib/bigip.rb` with Ruby's load path. The binding uses JSON and Open3.

```ruby
require "bigip"
client = BigIP::Client.new
policy = client.invoke("monitor_policy", "min 1 of { /Common/tcp /Common/https }")
puts policy.fetch("mode")
```

Results are Ruby hashes and arrays with string keys. A protocol rejection
raises BigIP::BindingError. A subprocess failure raises IOError.

Render this guide and the API documentation using
`rdoc README.rdoc lib/bigip.rb`. See the parent README for operations.

## API reference

- [BigIP::Client](ruby/client.md)
- [BigIP::BindingError](ruby/binding-error.md)

[Operations and error codes](protocol/README.md)
