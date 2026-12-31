# Tcl 9.1; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
proc sg {n} {uplevel 1 [list set $n 1]; return 1}
set c [lindex $argv 0]
try {error $c} on error {} [concat [list set w $c] {;} [list sg d]]
puts "R3 [string length $a]"; #3
