proc double_expr {x} {
    return [expr {[expr {$x * 2}]}]
}
set cmd foo
$cmd
