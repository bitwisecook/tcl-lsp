# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
set c [lindex $argv 0]
proc go {c} {
foreach j {1 2} {
catch {try {throw {A B} m} trap {A} {} [list catch [linsert [list su a $c] end]]}
}
catch {puts "R1 $d"} e; #1
}
go $c
