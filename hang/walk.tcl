proc walk {dir n} {
    if {$n == 0} { return }
    walk [file normalize $dir] [expr {$n - 1}]
    walk $n 0
}
walk /tmp 3
