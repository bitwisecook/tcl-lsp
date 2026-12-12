# BigIP::Client

[Ruby manual](../ruby.md#api-reference)

Calls the installed `f5-query` executable.



## new

`BigIP::Client.new(executable: "f5-query")`

## invoke

`client.invoke(operation, input)`

Returns the operation result with string keys.


See the [request example](../ruby.md). A rejected operation raises [BindingError](binding-error.md).
