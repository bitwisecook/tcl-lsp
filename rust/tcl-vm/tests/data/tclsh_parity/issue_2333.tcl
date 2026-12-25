# #2333: integer width, number formatting, `incr` of an unset variable, list
# bounds and index forms under each release.
proc show {body args} {
    proc f {x l} $body
    puts [list $body [catch {eval f $args} m] $m]
}
show {string is integer 4294967296} 1 {}
show {expr {0.1 + 0.2}} 1 {}
show {expr {$x / 3.0}} 1 {}
show {expr {$x * 1.1}} 3 {}
show {incr n $x} 1 {}
show {lreplace {a b c} 5 6 x} 1 {}
show {lindex $l 1+1} 1 {a b c}
show {lindex $l end-1} 1 {a b c}
show {lrange $l 1 end-0} 1 {a b c}
show {expr {2147483647 + $x}} 1 {}
show {incr x} 2147483647 {}
show {expr {1.0 / $x}} 0 {}
show {expr {int($x)}} 1e20 {}
show {expr {1 << $x}} 64 {}
show {string length [format %c 128512]} 1 {}
