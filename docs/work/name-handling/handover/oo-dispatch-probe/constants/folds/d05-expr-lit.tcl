puts [expr {1 + 2}]
puts [expr {2**64}]
# Jim converts doubles through a signed C integer. Use an in-range
# operand for Jim and exercise Tcl's out-of-range conversion unchanged.
if {[info exists tcl_platform(engine)] && ($tcl_platform(engine) eq "Jim")} {
    puts [expr {int(9.2e18)}]
} else {
    puts [expr {int(1e20)}]
}
puts [expr {0.1 + 0.2}]
puts [expr {"0x10" == 16}]
puts [expr {"abc" < "abd"}]
