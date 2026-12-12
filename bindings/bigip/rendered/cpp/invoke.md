# bigip::invoke

[Cpp manual](../cpp.md#api-reference)

```cpp
std::string bigip::invoke(std::string_view request, const char *executable = nullptr);
```

Pass a UTF-8 protocol envelope and optionally a path to f5-query. The returned
`std::string` owns the response. Inspect the JSON for operation errors.
An embedded NUL raises `std::invalid_argument`. A subprocess or response
failure raises `std::runtime_error`.

See the [example](../cpp.md) for compiling and linking the POSIX C transport
and invoking a monitor operation.
