# A procedure defined more than once, with and without a call between.
proc twice {} {return 1}
proc twice {} {return 2}
puts [twice]
proc twice {} {return 3}
puts [twice]

# The same text again, in another namespace and with other parameters.
namespace eval one {proc where {} {namespace current}}
namespace eval two {proc where {} {namespace current}}
puts [list [one::where] [two::where]]
proc same a {info level 0}
puts [same 1]
proc same {{a 5}} {info level 0}
puts [same]

# In a branch, in a loop, and by a name that is computed.
if {[info exists never]} {
    proc branch {} {return then}
} else {
    proc branch {} {return else}
}
puts [branch]
foreach n {1 2 3} {proc looped {} "return $n"}
puts [looped]
set name computed
proc $name {} {return "by name"}
puts [computed]

# It replaces itself: the running body goes on, the next call is the new one.
proc self {} {
    proc self {} {return new}
    return "old, then [self]"
}
puts [list [self] [self]]

# A first call that is recursive.
proc depth n {
    if {$n == 0} {return [info level]}
    depth [expr {$n - 1}]
}
puts [depth 5]
proc even n {if {$n == 0} {return 1}; odd [expr {$n - 1}]}
proc odd n {if {$n == 0} {return 0}; even [expr {$n - 1}]}
puts [list [even 10] [odd 10]]

# A body that is a procedure's argument, and one read back before the call.
proc copied {a {b 2}} {
    # comment
    return [expr {$a + $b}]
}
proc copy {from to} {
    set args {}
    foreach arg [info args $from] {
        if {[info default $from $arg value]} {
            lappend args [list $arg $value]
        } else {
            lappend args $arg
        }
    }
    uplevel 1 [list proc $to $args [info body $from]]
}
copy copied clone
puts [list [clone 1] [copied 1 5] [string equal [info body clone] [info body copied]]]

# A builtin defined by the file, deleted again, called by a later procedure.
proc incr {name args} {
    upvar 1 $name value
    append value !
}
set text go
incr text
puts $text
proc uses_incr {} {set t 1; incr t; return $t}
puts [uses_incr]
