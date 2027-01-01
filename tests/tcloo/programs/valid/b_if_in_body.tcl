set f 1
oo::class create C {
    if {$::f} {method a {} {return 1}} else {method a {} {return 2}}
}
puts [[C new] a]
