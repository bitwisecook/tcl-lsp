proc a {x} {puts [expr {1+$x}]}
proc b {} {list [expr {1/0}]}
proc d {} {puts [expr {1/0}]}
proc e {x} {lappend q [expr {$x*2}]}
proc f {} {set y [expr {1/0}]}
proc g {x} {set y [expr {$x+1}]}
proc h {x} {puts $x [expr {1+2}]}
proc k {} {return [expr {1/0}]}
proc m {} {expr {1/0}}
a 4
foreach p {b d f k m} {
    set rc [catch {$p} msg]
    puts "$p rc=$rc msg=$msg code=$::errorCode"
    puts "info: $::errorInfo"
    if {[info tclversion] >= 8.6} {
        puts "stack: [info errorstack]"
    }
}
puts [e 3]
puts [g 3]
h stdout
proc hj {x} {proc ::expr args {return hijack}; puts [expr {1+$x}]}
hj 1
rename ::expr {}
