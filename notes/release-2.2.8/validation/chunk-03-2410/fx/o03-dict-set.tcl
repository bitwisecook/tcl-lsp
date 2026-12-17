proc dset {n k v} {upvar 1 $n d; dict set d $k $v}
proc c {} {dset ::g a 2}
set g {a 1}
c
puts $g
