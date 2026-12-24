### z1
proc f {p} {
    if {$p <= 0} {return $b}
    set b 5
    puts x
}
puts [catch {f 0} m]$m
### z2
proc f {p} {
    if {$p <= 0} {return $b}
    set b 5
    f [expr {$p-1}]
}
puts [catch {f 0} m]$m
### z3
proc f {p} {
    if {$p <= 0} {puts $b}
    set b 5
    return $b
}
puts [catch {f 0} m]$m
### z4
proc f {p} {
    if {$p <= 0} {return $b}
    set b 5
    if {$c == 3} {}
    puts x
}
puts [catch {f 0} m]$m
### z5
proc f {p c} {
    if {$p <= 0} {return $b}
    set b 5
    if {$c == 3} {puts x}
}
puts [catch {f 0 1} m]$m
### z6
proc f {p c} {
    if {$p <= 0} {return $b}
    set b 5
    return ok
}
puts [catch {f 0 1} m]$m
### z7
proc f {p} { if {$p} {return [info exists b]}; set b 5; return ok }
puts [catch {f 1} m]$m
### z8
proc f {p} { foreach i {1 2} {if {$i == $p} {return $b}; set b 5}; return ok }
puts [catch {f 1} m]$m
