proc f {t} {upvar 0 a b; set b 5}
set n 41
f ::n
puts $n
