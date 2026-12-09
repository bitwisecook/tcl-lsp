proc double_expr {x} {
    return [expr {[expr {$x * 2}]}]
}
proc g {} { string length abc }
puts [double_expr 3]
