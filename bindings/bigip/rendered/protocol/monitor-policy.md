# monitor_policy

[Protocol reference](README.md)

## Input

A BIG-IP monitor expression as a JSON string. Use a qualified monitor path
such as `/Common/tcp`, `none`, or a quorum expression.

## Output

`mode` is `inherit`, `disabled`, `all_of`, or `at_least`. The latter
two return the qualified `monitors` array. `at_least` also returns the
integer `minimum`.

## Example

```sh
printf '%s' '{"version":1,"operation":"monitor_policy","input":"min 1 of { /Common/tcp /Common/https }"}' |
  f5-query binding
```

```json
{"version":1,"result":{"mode":"at_least","minimum":1,"monitors":["/Common/tcp","/Common/https"]}}
```
