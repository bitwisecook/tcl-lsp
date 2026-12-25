# #3013: names that fall back to the global namespace, self links, and
# element links across an unset.
namespace eval n {}
set g 1
puts [list [catch {set n::g} m] $m [catch {namespace eval n {set g}} m] $m]
proc self {} {upvar 0 x x}
puts [list [catch self m] $m]
proc elements {} {
    array set a {k 1}
    upvar 0 a(k) e
    unset a(k)
    puts [list [info exists e] [info exists a(k)] [array size a]]
    set e 2
    puts [list [info exists a(k)] [array get a] [catch {set e} m] $m]
    unset e
    puts [list [info exists a(k)] [catch {set e} m] $m]
}
elements
proc made args {upvar #0 made m; set seen [info exists m]; puts [list $args $seen]}
trace add variable made read made
puts [list [catch {set made} m] $m [info exists made]]
