# Tcl 8.6; the read marked #n fails in tclsh; warned by 7, v2.2.7; not by c9c6c3174b
try {} finally [concat [list puts -nonewline {}] ]
catch {puts "R1 $a"} e; #1
