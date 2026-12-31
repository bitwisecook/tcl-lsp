# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7, 0b08274bca; not by c9c6c3174b
set c [lindex $argv 0]
if {$c} {
catch {try {if {$c} {error x}} on error {} $xd}
}
puts "R1 [string length $a]"; #1
switch -glob $c {*}[list 1* {incr d} default $xd]
