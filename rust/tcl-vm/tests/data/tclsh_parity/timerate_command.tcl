# `timerate` arrives in 8.6 as `::tcl::unsupported::timerate`, which the
# library imports when the command is first used; 9.0 has it built in.
proc say c {puts "$c: [catch {uplevel #0 $c} m] $m"}
say {info commands timerate}
say {info commands ::tcl::unsupported::timerate}
if {[package vcompare [info tclversion] 8.6] < 0} {
    say {timerate {} 1}
    exit
}
if {[info tclversion] eq "8.6"} {
    say {namespace eval :: {namespace import ::tcl::unsupported::timerate}}
    say {namespace origin timerate}
    say {tcl::unsupported::timerate}
}
proc count c {puts "$c: [catch {lindex [uplevel #0 $c] 2} m] $m"}
proc labels c {
    set r [uplevel #0 $c]
    puts "$c: [llength $r]"
    foreach {number label} $r {puts "[string is double -strict $number] $label"}
}
labels {timerate {} 5}
labels {timerate {set x 1} 5 3}
labels {timerate -direct -overhead 0.5 {set x 1} 5}
labels {timerate -calibrate {} 5}
labels {timerate -calibrate -- {} -5}
say {timerate -calibrate {} 0}
say {timerate {error no} 100 0}
# A pause in an early pass makes `timerate` expect the next one past the time
# limit and stop, so a script that prints its count needs a very long limit.
count {timerate {incr n} 1000000000000 7}
say {set n}
count {timerate {if {[incr n] > 9} break} 1000000000000}
say {set n}
count {timerate {incr n; continue; incr n} 1000000000000 4}
say {set n}
count {timerate {after 1} 0}
count {timerate {after 1} -10}
proc r {} {timerate {return early} 1000; return late}
say r
proc local {} {set v 1; timerate {incr v} 1000000000000 5; set v}
say local
foreach c {
    {timerate} {timerate a b c d} {timerate -direct} {timerate -overhead 1}
    {timerate -overhead x {} 1} {timerate -overhead x a b c d}
    {timerate {} x} {timerate {} 1 x} {timerate {} 1.5} {timerate {} ""}
    {timerate -claibrate {} 10} {timerate -cal {} 10}
    {timerate -- -direct 1} {timerate {error boom} 10}
    {timerate -direct {error boom} 10} {timerate {return -code 7 x} 10}
} {
    say $c
    puts $errorCode
}
proc deep {} {
    timerate {
        error inner
    } 10
}
catch deep
puts $errorInfo
proc direct {} {
    timerate -direct {
        error inner
    } 10
}
catch direct
puts $errorInfo
say {coroutine c apply {{} {timerate {yield 1} 10}}}
