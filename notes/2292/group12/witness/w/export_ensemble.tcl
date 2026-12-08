namespace eval e {
    proc a {} {return a}
    proc b {} {return b}
    namespace export a
    namespace ensemble create
}
proc q {} { e b }
puts [list [catch q m] $m]
namespace eval e { namespace export b }
puts [list [catch q m] $m]
namespace eval e { namespace export -clear; namespace export a }
puts [list [catch q m] $m]
proc r {} {
    set out {}
    lappend out [catch {e b} m] $m
    namespace eval e { namespace export b }
    lappend out [catch {e b} m] $m
    namespace eval e { namespace export -clear }
    lappend out [catch {e a} m] $m
}
puts [r]
