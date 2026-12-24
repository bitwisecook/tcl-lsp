proc f {v} {foreach $v {1 2} {}}
set n 41
f ::n
puts $n
