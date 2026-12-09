proc double_expr {x} {
    return [expr {[expr {$x * 2}]}]
}
proc g {cmd} { $cmd }
proc rebind {} {uplevel #0 [list rename ::expr ::realexpr]; uplevel #0 {proc ::expr {e} {return "<$e>"}}}
g rebind
puts [double_expr 3]
