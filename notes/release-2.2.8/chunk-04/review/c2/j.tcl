### p0_uplevel
proc rep {b} {uplevel 1 $b}
proc f {p} {
    puts p$p
    if {$p <= 0} {return done}
    set p 1
    return [f [expr {$p-1}]]
}
puts [f 3]
### p0_no_uplevel
proc f {p} {
    puts p$p
    if {$p <= 0} {return done}
    set p 1
    return [f [expr {$p-1}]]
}
puts [f 3]
### p0_package
package require Tcl
proc f {p} {
    puts p$p
    if {$p <= 0} {return done}
    set p 1
    return [f [expr {$p-1}]]
}
puts [f 3]
### p0_level
proc f {p} {
    if {$p <= 0} {return done}
    puts [info level]
    set p 1
    return [f [expr {$p-1}]]
}
puts [f 3]
### p0_level_plain
proc f {p} {
    if {$p <= 0} {return done}
    puts [info level]
    set k 0
    return [f $k]
}
puts [f 3]
### p0_pkg_plain
package require Tcl
proc f {p} {
    if {$p <= 0} {return done}
    puts $p
    set k 0
    return [f $k]
}
puts [f 3]
### p0_pkg_bare
package require Tcl
proc f {p} {
    if {$p <= 0} {puts done; return}
    puts $p
    set k 0
    f $k
}
puts [f 3]
### p0_pkg_two
package require Tcl
proc f {p q} {
    if {$p <= 0} {return done$q}
    set k 0
    set j 4
    f [expr {$k * 2}] "a $j"
}
puts [f 3 1]
### p0_shared
proc u {} {uplevel 1 {set k 4; puts $k}}
proc f {} {set k 1; u; puts $k; return}
f
### p0_shared2
proc u {} {uplevel 1 {puts [expr {$k + 1}]}}
proc f {} {set k 1; u; return}
f
### p0_shared3
proc u {} {uplevel 1 {if {$k} {puts 1}}}
proc f {} {set k 1; u; return}
f
proc g {} {set k 0; u; return}
g
### p0_shared4
proc u {} {uplevel 1 {if {$k} {puts 1}}}
proc f {} {set k 1; u; return}
f
### p0_shared5
proc u {} {uplevel 1 {set j $k}}
proc f {} {set k 1; u; puts $j; return}
f
### p0_shared6
proc u {} {uplevel 1 {set j [string length $k]}}
proc f {} {set k abc; u; puts $j; return}
f
### z_for
proc f12 {p} {
    if {$p <= 0} {return [info exists a]}
    for {set z 0} {$z < 2} {incr z} {
        return $c
    }
    f12 [expr {$p-1}]
}
puts [catch {f12 1} m]<$m>
### z_for_min
proc f {} {
    set c 5
    for {set z 0} {$z < 2} {incr z} { return $c }
    puts x
}
puts [f]
### z_for_min2
proc f {c} {
    for {set z 0} {$z < 2} {incr z} { return $c }
}
puts [f 3]
### z_for_min3
proc f {c} {
    for {set z 0} {$z < 2} {incr z} { return $c }
    puts x
}
puts [f 3]
### z_for_break
proc f {c} {
    for {set z 0} {$z < 2} {incr z} { puts $c; break }
    return
}
puts [f 3]
### z_for_uplevel
proc rep {b} {uplevel 1 $b}
proc f {c} {
    for {set z 0} {$z < 2} {incr z} { return $c }
    puts x
}
puts [f 3]
### z_for_self
proc f {c} {
    for {set z 0} {$z < 2} {incr z} { return $c }
    f 2
}
puts [f 3]
### z_for_self_up
proc rep {b} {uplevel 1 $b}
proc f {c} {
    for {set z 0} {$z < 2} {incr z} { return $c }
    f 2
}
puts [f 3]
### z_while
proc rep {b} {uplevel 1 $b}
proc f {c} {
    set z 0
    while {$z < 2} { return $c }
    f 2
}
puts [f 3]
### z_if
proc rep {b} {uplevel 1 $b}
proc f {c} {
    set z 0
    if {$z < 2} { return $c }
    f 2
}
puts [f 3]
