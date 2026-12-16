set s ab; set nm s
puts [list app [append $nm cd] $s]
puts [list lap [lappend $nm e] $s]
puts [list set [set $nm z] $s]
puts [list setread [set $nm]]
set a(k) x; set nm a
puts [list appel [append ${nm}(k) y] [lappend ${nm}(k) w] [set ${nm}(k)]]
puts [list ie [info exists ${nm}(k)] [info exists $nm] [info exists ${nm}(no)]]
set nm s
append $nm 1; lappend $nm 2; puts [list bare $s]
puts [list apperr [catch {append $nm} r] $r]
set nm a
puts [list seterr [catch {set $nm 1} r] $r]
