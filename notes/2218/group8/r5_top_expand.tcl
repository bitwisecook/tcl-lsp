proc double_expr {x} {
    return [expr {[expr {$x * 2}]}]
}
proc shadow {e} {return "<$e>"}
set c {rename ::expr ::realexpr}
{*}$c
set c {rename ::shadow ::expr}
{*}$c
puts [double_expr 3]
