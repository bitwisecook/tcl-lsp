if {[package vcompare [package present Tcl] 8.7] < 0} {
    proc ::oo::Helpers::callback {method args} {
        # Compatibility implementation for Tcl 8.6.
        list [uplevel 1 {namespace which my}] $method {*}$args
    }
}


oo::class create Example {
    method Runtime {} {return}
    method start {ws} {return [callback Runtime $ws]}
}
puts [[Example new] start object]
