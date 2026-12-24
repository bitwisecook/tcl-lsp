# `binary format` fields without a count read one scalar, and a float field
# rounds or refuses an out-of-range double as each release does (#2999).
set maximum [expr {pow(2.0,128)-pow(2.0,104)}]
set boundary [expr {$maximum+pow(2.0,103)}]
set above [expr {$boundary+pow(2.0,75)}]
foreach {label value} [list max $maximum tie $boundary above $above overflow 1e300 negative -1e300] {
    binary scan [binary format f $value] H* hex
    puts [list $label $hex]
}
foreach script {
    {string length [binary format d {1 2}]}
    {string length [binary format d {}]}
    {string length [binary format d {{2}}]}
    {string length [binary format d2 {1 2}]}
} {
    puts [list [catch $script result] $result]
}
proc packed {field value} {
    if {[catch {binary format $field $value} result]} {
        return $result
    }
    binary scan $result H* hex
    return $hex
}
foreach field {a A b B h H c s S t i I n w W m f r R d q Q x X @ u} {
    set row [list $field]
    foreach value {1 {1 2} 010 abc} {
        lappend row [packed $field $value] [packed ${field}1 $value] [packed ${field}2 $value]
    }
    puts $row
}
foreach h {7ff8000000000000 fff8000000000000 7ff8000000000001 fff8000000000001 7ff0000000000000 fff0000000000000} {
    if {[catch {binary scan [binary format H* $h] Q v} e]} {puts $e; continue}
    if {![info exists v]} {continue}
    puts [list $h $v]
    puts [catch {binary format Q $v} r]
    if {[binary scan $r H* x]} {puts $x}
    puts [catch {expr {$v}} r]$r
    puts [catch {format %g $v} r]$r
    puts [catch {string is double "$v"} r]$r
}
