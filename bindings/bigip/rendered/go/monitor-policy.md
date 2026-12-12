# MonitorPolicy

[Go manual](../go.md#api-reference)

```go
type MonitorPolicy struct {
	Mode     string   `json:"mode"`
	Minimum  int      `json:"minimum,omitempty"`
	Monitors []string `json:"monitors,omitempty"`
}
```

MonitorPolicy retains the managed mode, threshold and qualified monitor paths.

See [monitor_policy](../protocol/monitor-policy.md#output) for each mode.
