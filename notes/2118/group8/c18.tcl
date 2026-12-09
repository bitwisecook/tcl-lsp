proc walk {n acc} {
  if {$n <= 0} { return $acc }
  set acc [expr {$acc + [
walk [expr {$n - 2}] 0]}]
  return [walk [expr {$n - 1}] $acc]
}
puts [walk 6 0]
puts [walk 4 1]
