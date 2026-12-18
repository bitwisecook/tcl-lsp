package require tcltest
namespace eval ns {proc test {n d args} {uplevel 1 [dict get $args -body]}; test t1 d -body {set x 1}; test t2 d -body {puts $x}}
