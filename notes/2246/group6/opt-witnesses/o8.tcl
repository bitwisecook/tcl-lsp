set d {a 1}
dict unset d a
puts [dict size $d]
dict with d {set q 1}
puts "d=$d"
