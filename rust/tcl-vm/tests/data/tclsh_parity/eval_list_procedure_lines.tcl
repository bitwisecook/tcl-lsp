# The lines of a procedure that `eval` of a list defines (#3786).
if {[catch {info frame 0}]} {
    puts "no info frame"
    exit
}
proc show {frame} {
    set out {}
    foreach key {type line proc cmd} {
        if {[dict exists $frame $key]} {lappend out [dict get $frame $key]}
    }
    return $out
}
eval [list proc q {} {
 set u 1

 puts [dict get [info frame 0] line]
 error x
}]
catch q m
puts $errorInfo
proc r {} {eval [list proc q2 {} {

 puts [show [info frame 0]]
 error x}]
 eval [list set loc 5]; puts $loc; catch {eval [list error "a b"]}; puts $::errorInfo
 uplevel 0 [list error {c
 d}]}
catch r; puts $errorInfo; catch q2; puts $errorInfo
