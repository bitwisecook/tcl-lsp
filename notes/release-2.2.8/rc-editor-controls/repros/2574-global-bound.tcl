set ws object
if {[package vcompare [package present Tcl] 8.7] < 0} {
    proc ::oo::Helpers::callback {method args} {
        # Compatibility implementation for Tcl 8.6.
        list [uplevel 1 {namespace which my}] $method {*}$args
    }
}

after 300 [callback Runtime $ws]
