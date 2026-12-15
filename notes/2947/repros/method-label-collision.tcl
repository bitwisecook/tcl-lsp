if {[package vcompare [info patchlevel] 8.6] < 0} {
    puts method
    puts lambda
    return
}
oo::class create ::oo {
    method apply#0 {} {set methodLocal method; return $methodLocal}
}
oo create object
puts [object apply#0]
apply {{} {set lambdaLocal lambda; puts $lambdaLocal} ::oo}
