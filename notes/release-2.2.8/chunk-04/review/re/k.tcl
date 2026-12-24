### gcd
proc gcd {a b} { if {$b == 0} {return $a}; return [gcd $b [expr {$a % $b}]] }
puts [gcd 12 18]
### fact
proc fact {n {acc 1}} {
    if {$n <= 1} { return $acc }
    return [fact [expr {$n - 1}] [expr {$acc * $n}]]
}
puts [fact 5]
### count
proc count {n} { if {$n == 0} { return done }; puts $n; count [expr {$n-1}] }
count 3
### rev
proc rev {l acc} {
    if {[llength $l] == 0} { return $acc }
    set head [lindex $l 0]
    set rest [lrange $l 1 end]
    return [rev $rest [linsert $acc 0 $head]]
}
puts [rev {a b c} {}]
### catchm
proc try3 {n} {
    if {$n == 0} { return fail }
    if {[catch {error e$n} msg]} { puts $msg }
    return [try3 [expr {$n-1}]]
}
puts [try3 3]
### regexp
proc scan1 {s n} {
    if {![regexp {^(.)(.*)$} $s all c rest]} { return $n }
    puts $c
    return [scan1 $rest [expr {$n+1}]]
}
puts [scan1 abc 0]
### helper
proc log {m} { puts "log: $m" }
proc walk {l} { if {[llength $l] == 0} {return ok}; log [lindex $l 0]; return [walk [lrange $l 1 end]] }
puts [walk {a b}]
### whileb
proc f {n} { set i 0; while {1} {incr i; if {$i > 3} {break}}; if {$n == 0} {return $i}; return [f [expr {$n-1}]] }
puts [f 3]
### foreach
proc f {n acc} { foreach x {1 2} {set y [expr {$x+$acc}]; puts $y}; if {$n == 0} {return $acc}; return [f [expr {$n-1}] $acc] }
puts [f 1 0]
### lassign
proc f {a b} {lassign [list $a $b] x y; if {$a == 0} {return $x.$y}; return [f [expr {$a-1}] $a]}
puts <[f 3 1]>
### switch
proc f {l} { switch -- [lindex $l 0] { {} {return end} a {puts A} default {puts other} }; f [lrange $l 1 end] }
puts [f {a b}]
### dbg
set debug 0
proc work {x} {
    set debug 0
    set y [expr {$x+1}]
    if {$debug} {puts "dbg $y"}
}
work 3
### deadloop
proc work {x} { puts $x; if {0} {puts never} }
work 3
### listc
proc f {l} { if {![llength $l]} return; puts [lindex $l 0]; f [lrange $l 1 end] }
f {a b}
