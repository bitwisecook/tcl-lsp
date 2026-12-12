# Function replay

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub fn replay(log: &str, scope: &ReplayScope<'_>, order: RecordOrder) -> Replay
```

Expand description

Normalise one captured log snapshot. Times are opaque ordering evidence. Folded counts come only from complete, unambiguous groups in the requested scope.
