### x1
proc P {body} {uplevel 1 $body}
proc q {} {P {if {0} {puts z}}}
puts [q]
### x2
proc P {body} {uplevel 1 $body}
proc q {y} {P {puts a; if {$y} {puts [expr {1+2}]}}}
q 1
### x3
proc P {body} {uplevel 1 $body}
proc q {} {P {set k 1; puts $k}}
q
### x4
proc P {body} {uplevel 1 $body}
proc q {} {
    P {
        set k 1
        if {$k > 3} {puts big}
        puts $k
    }
    return done
}
puts [q]
### x5
proc with_log {body} {
    uplevel 1 $body
}
proc q {n} {
    with_log {
        set total [expr {$n * 2 + 0}]
        puts $total
    }
    with_log {
        puts [string length abc]
    }
}
q 4
### x6
proc P {body} {uplevel 1 $body}
P {if {1} {puts hi}}
### x7
proc P {body} {uplevel 1 $body}
proc q {c} {P {if {$c} {puts [string toupper x]} else {puts [expr {3*4}]}}}
q 0
