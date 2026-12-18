set l {a b c}
set s abc
set out {}
set acc {}
set i 0
format %s%s {[scan 0 %d i]} "[string index $s $i]"
