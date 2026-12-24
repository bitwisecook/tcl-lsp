proc f {v} {try {error a} on error $v {}}
set n 41
f ::n
puts $n
