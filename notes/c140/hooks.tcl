proc a {x} {
 proc p {} "puts $x"
 namespace eval ns "puts $x"
 foreach i $x "puts $i"
 switch $x a "puts $x"
 catch "puts $x"
 apply [list {} "puts $x"]
 oo::define C "method m {} {}; puts $x"
 uplevel 1 "puts $x"
 interp eval {} "puts $x"
 set y [proc p {} "puts $x"]
 set y [namespace eval ns "puts $x"]
 set y [foreach i $x "puts $i"]
 set y [switch $x a "puts $x"]
 set y [catch "puts $x"]
 set y [oo::define C "method m {} {}; puts $x"]
 set y [uplevel 1 "puts $x"]
 set y [interp eval {} "puts $x"]
}
