# BIG-IP Go binding

[Manual index](../README.md) · [Source](../go/doc.go)

Package bigip runs offline BIG-IP operations using f5-query from PATH or a caller-selected executable. Import this module from a local Go module replacement and run go doc for the API. Calls accept contexts and cancel the child process when the context expires.

```go
client := bigip.Client{}
policy, err := client.ParseMonitorPolicy(ctx, "min 1 of { /Common/tcp /Common/https }")
```

The generic Invoke method accepts the input shapes in the parent README. Pass a result pointer. Protocol rejection returns `*APIError`.

## Go API

### `APIError`

```go
type APIError struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}
```

APIError describes a rejected versioned operation.

### `Error`

```go
func (err *APIError) Error() string
```

### `Client`

```go
type Client struct {
	Executable string
}
```

Client runs one offline request through the specified f5-query executable.

### `Invoke`

```go
func (client Client) Invoke(ctx context.Context, operation string, input any, result any) error
```

Invoke executes one operation and unmarshals its result into a pointer.

### `ParseMonitorPolicy`

```go
func (client Client) ParseMonitorPolicy(ctx context.Context, expression string) (MonitorPolicy, error)
```

ParseMonitorPolicy parses a native monitor expression into its managed policy.

### `MonitorPolicy`

```go
type MonitorPolicy struct {
	Mode     string   `json:"mode"`
	Minimum  int      `json:"minimum,omitempty"`
	Monitors []string `json:"monitors,omitempty"`
}
```

MonitorPolicy retains the managed mode, threshold and qualified monitor paths.
