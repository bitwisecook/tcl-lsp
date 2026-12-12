# APIError

[Go manual](../go.md#api-reference)

```go
type APIError struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}
```

APIError describes a rejected versioned operation.

## Error

```go
func (err *APIError) Error() string
```

Use the standard `errors.As` helper when handling a rejected operation.

```go
var rejection *bigip.APIError
if errors.As(err, &rejection) {
    log.Print(rejection.Code, rejection.Message)
}
```
