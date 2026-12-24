### x1
proc g x {return $x}
proc f3 {p} {
    set b 2; set c 0
    if {$p <= 0} {return $p}
    set p [expr {(($b * $b) * $c)}]
    return [g [expr {$p-1}]]
}
puts [f3 3]
### x2
proc f3 {p} {
    if {$p <= 0} {return $p}
    set p 0
    return [f3 [expr {$p-1}]]
}
puts [f3 3]
### x3
proc f3 {p} {
    incr a
    if {$p <= 0} {return $p}
    set p 0
    return [f3 [expr {$p-1}]]
}
puts [f3 3]
### x4
proc g x {return $x}
proc f3 {p} {
    if {$p <= 0} {return $p}
    set p 7
    return [g [expr {$p-1}]]
}
puts [f3 3]
### x5
proc g x {return $x}
proc f3 {p} {
    if {$p <= 0} {return $p}
    set p 7
    g [expr {$p-1}]
}
puts [f3 3]
### x6
proc f3 {p} {
    if {$p <= 0} {return $p}
    set p 7
    set r [expr {$p-1}]
    return $r
}
puts [f3 3]
### x7
proc f {n} {set c uplevel; if {$n == 0} {set k $n; dict for {a b} {level 1} {$c 1 {puts [info exists k]}}}; return x}
puts [catch {f 0} m]$m
### x8
proc f {n} {set c eval; set k $n; $c {puts [info exists k]}; return x}
puts [catch {f 0} m]$m
### x9
proc f {n} {set c eval; set k $n; foreach i 1 {$c {puts [info exists k]}}; return x}
puts [catch {f 0} m]$m
### x10
proc h s {uplevel 1 $s}
proc f {n} {set k $n; foreach i 1 {h {puts [info exists k]}}; return x}
puts [catch {f 0} m]$m
### x11
proc f {n} {set k $n; foreach i 1 {zz {puts [info exists k]}}; return x}
proc zz s {uplevel 1 $s}
puts [catch {f 0} m]$m
