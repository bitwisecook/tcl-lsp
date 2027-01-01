# An `unset` takes the traces with it: what its callbacks do to a new variable of the name fires none.
proc S {n1 n2 op} { puts [list S $n1 $n2 $op]; catch {set ::g(z) 1} }
array set g {q 1}
trace add variable g write S
trace add variable g unset S
unset g
puts "exists: [array exists ::g] [trace info variable g]"
proc T {n1 n2 op} { puts [list T $n1 $n2 $op]; set ::h 1 }
set h 1; trace add variable h {write unset} T; unset h; puts [info exists h][trace info variable h]
array set k {a 1 b 2}
proc U {n1 n2 op} { puts [list U $n1 $n2 $op]; set ::k(a) 5; set ::k(c) 5 }
trace add variable k write U; trace add variable k(a) {write unset} U
unset k(a); puts [lsort [array names k]]
unset k; puts [lsort [array names k]]
