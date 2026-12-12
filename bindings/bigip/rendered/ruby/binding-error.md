# BigIP::BindingError

[Ruby manual](../ruby.md#api-reference)

A `StandardError` raised when an offline operation is rejected.
Use the inherited `message` and the [protocol error code](../protocol/README.md#errors).

## new

`BigIP::BindingError.new(code, message)`

## code

The machine-readable rejection identifier.

```ruby
begin
  BigIP::Client.new.invoke("monitor_policy", "/Common/tcp")
rescue BigIP::BindingError => error
  warn "#{error.code}: #{error.message}"
end
```
