set errorCode NONE; set errorInfo {}
proc t s {set c [catch {uplevel #0 $s} m]; puts [list $s $c $m $::errorCode]; set ::errorCode NONE}
t {package ifneeded a 1.2 {set a 1}}
t {package ifneeded a 1.10 {set a 1}}
t {package ifneeded a 1.0 {set a 1}}
t {package versions a}
t {package versions nosuch}
t {package versions}
t {package versions a b}
t {package ifneeded a 1.2}
t {package ifneeded a 9}
t {package ifneeded b 1.2a1 {}}
t {package ifneeded b 1.2.3b4 {}}
t {package ifneeded b 1.a {}}
t {package provide c 1.2a1}
t {package provide c}
t {package provide c 1.2b1}
t {package provide nosuch}
t {package vcompare 1.2a1 1.2}
t {package vcompare 1.2 1.10}
t {package vcompare 1.2b 1}
t {package vsatisfies 1.2a1 1}
t {package vsatisfies 1.2 1.1}
t {package vsatisfies 1.2 1.1-}
t {package vsatisfies 1.2 1-2 3}
t {package vsatisfies 1.2 1-2-3}
t {package vsatisfies x 1}
t {package vsatisfies 1}
t {package forget}
t {package forget nosuch a}
t {package versions a}
t {package require}
t {package require -exact}
t {package require -exact x}
t {package require -exact x 1 2}
t {package require nosuchpkg}
t {package require nosuchpkg 1.2}
t {package require -exact nosuchpkg 1.2}
t {package require nosuchpkg 1.x}
t {package present}
t {package present c}
t {package present c 2}
t {package present -exact c 1.2a1}
t {package present nosuchq}
t {package present nosuchq 1.2}
t {package present -exact nosuchq 1.2}
t {package present nosuchq 1.2 3-4}
# Tcl 8.5 leaves the rejected version's message in front of this one.
if {[info tclversion] ne "8.5"} {
    t {package present nosuchq 1.2- 3}
    t {package present nosuchq 1-2}
}
t {package unknown a b}
t {package bogus}
t {package}
t {package p}
t {package ifneeded}
t {package ifneeded a 1 b c}
t {package provide}
t {package provide a b c}
t {package vcompare 1}
t {package vcompare 1 2 3}
t {package names a}
t {package unknown {}}
t {package unknown}
package ifneeded d 1.0 {package provide d 1.0; error oops}
t {package require d}; puts $errorInfo
package ifneeded e 1.0 {set x 1}
t {package require e}; puts $errorInfo
package ifneeded f 1.0 {package provide f 2.0}
t {package require f}; puts $errorInfo
package ifneeded g 1.0 {package require h}
package ifneeded h 1.0 {package require g}
t {package require g}; puts $errorInfo
package ifneeded i 1.0 {break}
t {package require i}; puts $errorInfo
package ifneeded j 1.0 {return -code 7 x}
t {package require j}; puts $errorInfo
package ifneeded k 1.0 "\n\nnosuch"
t {package require k}; puts $errorInfo
package unknown {foo bar}
t {package require l 1.2}; puts $errorInfo
