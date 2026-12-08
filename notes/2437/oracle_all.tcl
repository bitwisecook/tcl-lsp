proc show {label script} {
    if {[catch {uplevel #0 $script} r]} { puts "$label => ERROR: $r" } else { puts "$label => <$r>" }
}
show "2387 loop i" {set l {a b c}; for {set i 0} {$i < 5} {incr i} {}; set i}
show "2387 quoted lindex" {set l {a b c}; set i 5; set x "<[lindex $l $i]>"}
show "2387 lrange \$l 5 end" {set l {a b c}; lrange $l 5 end}
show "2387 lrange {a b c} 5 end" {lrange {a b c} 5 end}
show "2387 lrange \$l 3 end" {set l {a b c}; lrange $l 3 end}
show "2387 string range abc 5 end" {string range abc 5 end}
show "2387 lreplace {a b c} 5 end X" {lreplace {a b c} 5 end X}
show "2387 lreplace {a b c} 3 end X" {lreplace {a b c} 3 end X}
show "2437 lrange" {set l [lrange {a b c d e} 0 2]; list [llength $l] <[lindex $l 9]>}
show "2437 lreverse" {set l [lreverse {c b a}]; list [llength $l] <[lindex $l 9]>}
show "2437 lrepeat" {set l [lrepeat 3 a]; list [llength $l] <[lindex $l 9]>}
show "2437 concat" {set l [concat a {b c}]; list [llength $l] <[lindex $l 9]>}
show "2437 join" {set l [join {{a b} c}]; list [llength $l] <[lindex $l 9]>}
show "2437 lsort" {set l [lsort {c b a}]; list [llength $l] <[lindex $l 9]>}
show "2438 lindex list" {list <[lindex [list a b c] 9]>}
show "2438 string index repeat" {list <[string index [string repeat a 3] 9]>}
show "2438 string repeat 8.4?" {string repeat a 3}
