# BIG-IP Go binding

[Manual index](../README.md) · [Source](../go/doc.go)

Package bigip runs offline BIG-IP operations using f5-query from PATH or a caller-selected executable. Import this module from a local Go module replacement and run go doc for the API. Calls accept contexts and cancel the child process when the context expires.

```go
client := bigip.Client{}
policy, err := client.ParseMonitorPolicy(ctx, "min 1 of { /Common/tcp /Common/https }")
```

The generic Invoke method accepts the input shapes in the parent README. Pass a result pointer. Protocol rejection returns `*APIError`.

## API reference

- [Client](go/client.md)
- [APIError](go/api-error.md)
- [MonitorPolicy](go/monitor-policy.md)

[Operations and error codes](protocol/README.md)
