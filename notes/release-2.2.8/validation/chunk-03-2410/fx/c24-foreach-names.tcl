proc bump {n} {upvar 1 $n v; incr v}
proc c {} {foreach n {::g ::h} {bump $n}}
set g 1
set h 1
c
puts $g,$h
