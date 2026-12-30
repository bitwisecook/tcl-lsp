# #3560: an array trace does not fire again from its own callback for an element that does not exist yet
array set C {}
set n 0
proc sf {n1 n2 op} {
    global C
    puts "sf $n1 $n2 $op"
    if {[incr ::n] > 8} {error deep}
    if {[info exists C($n2)]} {puts exists; set C($n2) 1} else {puts [catch {set C($n2) made} m]$m}
    puts [catch {set C($n2)} m]$m
    puts [catch {set C(other)} m]$m
}
trace add variable C read sf
puts [catch {set C(a)} m]$m
puts [catch {set C(b)} m]$m
puts [lsort [array names C]]
trace remove variable C read sf

proc wr {n1 n2 op} {
    global C
    puts "wr $n2 $op"
    if {[incr ::n] > 16} {error deep}
    set C($n2) again
    unset C($n2)
    set C($n2) third
}
set n 0
trace add variable C {write unset} wr
set C(new) 1
puts $C(new)
puts $n

namespace eval t {
    variable testConstraints
    array set testConstraints {}
    proc SafeFetch {n1 n2 op} {
        variable testConstraints
        if {$n2 eq {}} {return}
        if {![info exists testConstraints($n2)]} {
            if {[catch {testConstraint $n2 [eval [ConstraintInitializer $n2]]}]} {
                testConstraint $n2 0
            }
        }
    }
    proc ConstraintInitializer c {return "expr {{$c} eq {unix}}"}
    proc testConstraint {c {value ""}} {
        variable testConstraints
        if {[llength [info level 0]] == 2} {return $testConstraints($c)}
        set testConstraints($c) $value
    }
    trace add variable testConstraints read [namespace code SafeFetch]
    puts "[testConstraint unix] [testConstraint win]"
}
