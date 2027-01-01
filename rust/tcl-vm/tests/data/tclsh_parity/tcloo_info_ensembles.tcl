# `::oo::InfoClass` and `::oo::InfoObject`, the ensembles inside `info`.
if {[package vcompare [package present Tcl] 8.6]<0} {puts "no TclOO"; exit}
puts [lsort [info class methods oo::class -private]]
puts [lsort [info class methods oo::object -private]]
puts [lsort [info class methods oo::class -all -private]]
foreach s {public unexported private} {puts "$s [catch {lsort [info class methods oo::class -scope $s]} m] $m"}
puts [lsort [info commands ::oo::*]]
foreach c {::oo::InfoClass ::oo::InfoObject} {
 puts [namespace exists $c]; puts [lsort [info commands ${c}::*]]
 puts "$c [catch {$c} m] $m"
 puts "[catch {$c bogus} m] $m"
 puts "[catch {$c class} m] $m"
 puts "[catch {$c class oo::class} m] $m"
 puts "[catch {$c superclass oo::class} m] $m"
 puts [catch {namespace ensemble configure $c} m]; puts $m
 puts [catch {${c}::superclass oo::class} m]$m
 puts [catch {${c}::superclass} m]$m
 puts [catch {${c}::isa object oo::class} m]$m
}
puts [dict get [namespace ensemble configure info] -map]
