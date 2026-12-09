proc double_expr {x} {
    return [expr {[expr {$x * 2}]}]
}
proc g {cmd} { {*}$cmd }
