proc f {n} {return [expr {int($n == 0 ? 1 : [f [expr {$n-1}]] + 1)}]}
puts [f 3]
