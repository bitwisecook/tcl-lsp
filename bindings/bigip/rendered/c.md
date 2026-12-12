# BIG-IP C binding

[Manual index](../README.md) · [Source](../c/manual.dox)

From the parent binding directory, build the POSIX transport with

```sh
cc -std=c11 -c c/bigip.c -o bigip.o
doxygen c/Doxyfile
```

Link bigip.o into your C application. Put f5-query on PATH or pass its path explicitly. Release a successful response with bigip_free.

```c
char *response;
if (bigip_invoke(NULL,
    "{\"version\":1,\"operation\":\"monitor_policy\",\"input\":\"/Common/tcp\"}",
    &response) == BIGIP_OK) {
  puts(response);
  bigip_free(response);
}
```

Use the application's JSON library to inspect the result or error. For C++17, see the [BIG-IP C++ binding](cpp.md).

## API reference

- [bigip_status](c/bigip_status.md)
- [bigip_invoke](c/bigip_invoke.md)
- [bigip_free](c/bigip_free.md)

[Operations and error codes](protocol/README.md)
