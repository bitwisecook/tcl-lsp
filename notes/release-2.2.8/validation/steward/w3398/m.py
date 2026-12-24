import sys;sys.path.insert(0,'../w299');import val
pre='proc f {} {\n array set d {1 a 2 b 3 3 4 4}\n set k 0\n'
B={'expr_idx':' puts [expr {$d([incr k]) eq "a"}]','expr_cmd':' puts [expr {[incr k]+1}]','if_cmd':' if {[incr k] > 0} {puts y}',
'word_idx':' puts $d([incr k])','word_cmd':' puts [incr k]','while':' while {[incr k] < 3} {puts $k}','expr_two':' puts [expr {[incr k]+[incr k]}]','idx_two':' puts [expr {$d([incr k]) eq $d([incr k])}]','stmt':' incr k\n puts $k','stmt_dead':' incr k\n puts done','ifelse':' if {$d([incr k]) eq "a"} {puts y} else {puts n}','ret':' return [incr k]','setx':' set x [incr k]\n puts $x','amt':' puts [incr k 5]','deadset':' set x [incr k]\n puts z'}
P={n:pre+b+'\n}\nputs [f]' for n,b in B.items()}
val.go(P,sys.argv[1:],('8.4','8.6'))
