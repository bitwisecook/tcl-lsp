# An object that its own method or destructor deletes.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {set c [catch {uplevel #0 $s} m o]; puts "$c|$m"}
oo::class create C {
  variable thing
  constructor {} {set thing something; variable other 5}
  destructor {
    $::how
    puts "compiled [catch {set thing} m] $m"
    puts "eval [catch {eval {set thing}} m] $m"
    puts "exists [info exists thing] [catch {eval {info exists thing}} m] $m"
    puts "set [catch {eval {set thing 4}} m] $m / [catch {set thing} m] $m"
    puts "locals [info locals] vars [info vars]"
    puts "other [catch {my variable other; set other} m] $m"
    puts "ns [namespace current] [namespace exists [namespace current]] [lsort [info commands [namespace current]::*]]"
    puts "var [catch {variable other; set other} m] $m"
    puts "self [catch {self} m] $m [catch {self namespace} m] $m [catch {self class} m] $m [catch {self method} m] $m."
    puts "proc [catch {proc x {} {return 1}; x} m] $m"
  }
  method nuke {} {
    $::how
    puts "compiled [catch {set thing} m] $m"
    puts "eval [catch {eval {set thing}} m] $m"
    puts "other [catch {my variable other; set other} m] $m"
    puts "ns [namespace current] [namespace exists [namespace current]]"
    puts "self [catch {self} m] $m [catch {self namespace} m] $m [catch {self class} m] $m"
    puts "next [catch {next} m] $m"
    return done
  }
}
proc byname {} {uplevel 1 {rename [self] {}}}
proc byns {} {uplevel 1 {namespace delete [namespace current]}}
proc bydestroy {} {uplevel 1 {[self] destroy}}
proc none {} {}
# Tcl 8.6 crashes in all but the first.
set hows none
if {[package vcompare [package present Tcl] 9] >= 0} {lappend hows byname byns bydestroy}
foreach how $hows {
  puts "=== $how"
  t {[C create c] destroy}
  t {info commands c}
  t {C create d; rename d {}}
  t {info commands d}
  if {$how ne "none"} {
  puts "--- method"
  set body [info class destructor C]
  oo::define C destructor {puts dtor}
  t {[C create e] nuke}
  t {info commands e}
  oo::define C destructor $body
  }
}
