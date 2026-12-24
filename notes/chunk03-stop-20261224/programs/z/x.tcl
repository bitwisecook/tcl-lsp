proc h {b} {uplevel 1 $b}
proc p {} {
    set i 0
    h {
        while {$i < 3} {incr i; if {$i == 2} continue; puts $i}
        switch -- $i {3 {puts three} default {puts other}}
        foreach q {a b} {puts $q$i}
    }
    set body {puts "in $i"}
    uplevel 0 $body
}
p
