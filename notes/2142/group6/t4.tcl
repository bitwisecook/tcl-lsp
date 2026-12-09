proc p {} {
    trace add variable f write {apply {{n1 n2 op} {upvar 1 $n1 v; puts $v}}}
    set f 0
    try {error boom} finally {set f 1}
}
catch {p} m
puts $m
