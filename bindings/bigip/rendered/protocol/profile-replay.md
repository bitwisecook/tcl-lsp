# profile_replay

[Protocol reference](README.md)

## Input

An object with `virtual_path`, `rule`, `event`, and `records`, all
strings. The records field contains the captured profiler text. Set
`newest_first` to true when the capture is in reverse order; it defaults
to false.

## Output

- `frames` preserves frame kind, subject, parent, capture lines and raw times, flow and TMM.
- `instructions` reports the observed opcode, frame parent and capture line.
- `command_stacks` and `opcode_stacks` contain a stack and a decimal string count.
- `incomplete_events`, `malformed_lines`, `unattributed_records`, and `capture_notices` record limitations of the capture.

Frame parent indices refer to the returned `frames` array. Report raw times
as capture metadata. Counts and order come from trace records, and these
records do not measure instruction durations.

## Example

From the repository root, replay the [branch trace fixture](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/tests/profile_cases/branch-trace.txt).

```sh
jq -n --rawfile records bindings/bigip/examples/branch-trace.txt '
  {version:1, operation:"profile_replay", input:{
    virtual_path:"/Common/__tcl_lsp_probe_fu21_s1_vs_b",
    rule:"/Common/__tcl_lsp_probe_fu21_s1_branch",
    event:"HTTP_REQUEST", records:$records
  }}' |
  f5-query binding | jq '.result.opcode_stacks[:3]'
```
