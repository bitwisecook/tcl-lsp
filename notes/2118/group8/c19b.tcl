proc count {n acc} {
  if {$n <= 0} { return $acc }
  set note {line one
line two}
  return [count [expr {$n - 1}] [string length $note]]
}
puts [count 3 0]
