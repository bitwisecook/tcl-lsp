# `lrepeat` with few operands and small counts.
foreach script {
    {lrepeat} {lrepeat 0} {lrepeat 2} {lrepeat 0 a} {lrepeat -1 a} {lrepeat x a} {lrepeat 2 a b}
} {
    puts [list $script [catch $script result] $result]
}
proc compiled {} {
    list [catch {lrepeat 0 a} result] $result
}
puts [compiled]
