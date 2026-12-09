proc build {n acc} {
  if {$n <= 0} { return $acc }
  return [build [expr {$n - 1}] "$acc{first
second}"]
}
puts [build 2 x]
