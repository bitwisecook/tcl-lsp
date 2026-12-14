set v(k) 1
set x 1
foreach {label script} {
    read-array {set v}
    write-array {set v 2}
    read-scalar-as-array {set x(k)}
    write-scalar-as-array {set x(k) 2}
    incr-array {incr v}
    incr-scalar-as-array {incr x(k) 1}
    write-missing-namespace {set nowhere::value 2}
    read-missing-namespace {set nowhere::value}
    read-missing-element {set v(absent)}
    read-missing-scalar {set absent}
    cell-control {list $x $v(k)}
} {
    set ::errorCode NONE
    set rc [catch $script result]
    puts [list $label $rc $result $::errorCode]
}
