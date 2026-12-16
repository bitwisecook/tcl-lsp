proc p {} { set x 1; set r [unset x]; if {[info exists x]} { puts yes } else { puts no } }
p
