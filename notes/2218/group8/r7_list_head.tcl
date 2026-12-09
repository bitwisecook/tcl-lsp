proc double_expr {x} {
    return [expr {[expr {$x * 2}]}]
}
proc g {a b c} { $a $b $c }
proc shadow {e} {return "<$e>"}
g rename ::expr ::realexpr
g rename ::shadow ::expr
puts [double_expr 3]
