proc ::sum {ns} {
  set total 0
  foreach n $ns { set total [expr {$total + $n}] }
  return $total
}
puts [::sum {1 2 3}]
