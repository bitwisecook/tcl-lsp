# Tcl 9.0; the read marked #n fails in tclsh; warned by 7, v2.2.7, 0b08274bca; not by c9c6c3174b
catch {dict for {i j} [list 1 $c] [list sg d]}
puts "R1 [string length $a]"; #1
switch -exact $c [concat [list 0 - 1 [list apply [list {} [linsert [list error $c] end]]]]]
