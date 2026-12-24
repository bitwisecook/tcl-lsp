set n 0; foreach i {1 2 3} {incr n $i}; puts $n; append s x; append s y; puts $s; if {[regexp {a(.)} xab - m]} {puts $m}
