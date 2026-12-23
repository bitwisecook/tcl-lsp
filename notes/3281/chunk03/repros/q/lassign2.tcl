proc p {} {set n {1 2}; lassign $n m n; puts "$m $n"}
puts [catch p r]$r
