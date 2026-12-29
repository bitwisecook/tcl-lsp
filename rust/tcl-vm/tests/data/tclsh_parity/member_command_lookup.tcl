# A member command of a later release does not hide a global command.
foreach {space script} {
    ::tcl::array {set x 1}
    ::tcl::array {array set a {k v}; set a(k)}
    ::tcl::array {set x 1; unset x}
    ::tcl::array {::tcl::array::set x {k v}}
    ::tcl::dict {set x 1}
    ::tcl::dict {set x 1; unset x}
    ::tcl::dict {append x 1}
} {
    puts [list $space $script [catch {namespace eval $space $script} result] $result]
}
namespace eval ::tcl::array {}
proc ::tcl::array::mine {} {array set a {k v}; set a(k)}
puts [catch ::tcl::array::mine result]:$result
