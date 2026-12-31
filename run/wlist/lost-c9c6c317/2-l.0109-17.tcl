# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7, 0b08274bca; not by c9c6c3174b
puts "R1 [string length $b]"; #1
switch -- $c 0 $xa 1 $xd
catch {
time [list set d 1]
}
