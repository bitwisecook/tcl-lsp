set n 9223372036854775807
puts [list direct [incr n] $n]
set n 9223372036854775807
puts [expr {$n + 1}]
puts [list after-expr [incr n] $n]
