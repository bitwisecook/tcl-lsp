# BIG-IP C binding

[Manual index](../README.md) · [Source](../c/manual.dox)

From the parent binding directory, build the POSIX transport with

```c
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

## C API

### `bigip_status`

| Status | Meaning |
| --- | --- |
| `BIGIP_OK` | A JSON response was received. |
| `BIGIP_INVALID_ARGUMENT` | A required argument was missing. |
| `BIGIP_PROCESS_ERROR` | The process could not run the request. |
| `BIGIP_OUTPUT_ERROR` | The response could not be read. |

### `bigip_invoke`

```c
bigip_status bigip_invoke(const char *executable, const char *request, char **response);
```

| Parameter | Meaning |
| --- | --- |
| `executable` | Path or name of `f5-query`. Use `NULL` to search `PATH`. |
| `request` | NUL-terminated UTF-8 version 1 request. |
| `response` | Receives the NUL-terminated JSON envelope on success. Set to `NULL` on failure. |

The return value reports transport status. Operation errors are carried in the JSON envelope.

### `bigip_free`

```c
void bigip_free(char *response);
```

Release the response returned by `bigip_invoke`.
