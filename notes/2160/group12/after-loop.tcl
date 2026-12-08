proc a1 {} { set out {}; foreach a {1 2 3} { foreach q {1 2} { lappend out $a$q }; if {$a == 3} break }; return $out }
proc a2 {} { set out {}; foreach a {1 2 3} { while {[llength $out] < 2} { lappend out w$a }; if {$a == 2} continue; lappend out $a }; return $out }
proc a3 {} { set out {}; foreach q {1 2} { lappend out $q }; break }
proc a4 {} { set out {}; for {set i 0} {$i < 2} {incr i} { lappend out $i }; continue }
proc a5 {} { set out {}; foreach q {1 2} { lappend out $q }; set x [break]; return $x }
proc a6 {} { set out {}; set i 0; while {$i < 2} { incr i; foreach q {1 2} { if {$q == 2} break; lappend out $i$q }; if {$i == 1} continue; lappend out e$i }; return $out }
proc a7 {} { set out {}; foreach a {1 2} { foreach b {x y} { if {$b eq "y"} { lappend out y } }; if {$a == 1} { continue } ; lappend out a$a }; return $out }
foreach t {a1 a2 a3 a4 a5 a6 a7} { puts "$t: [list [catch {$t} r] $r]" }
