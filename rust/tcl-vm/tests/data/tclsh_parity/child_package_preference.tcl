if {[package vcompare [info tclversion] 8.5] < 0} {
    puts legacy
} else {
    proc pick {child} {
        $child eval {
            package ifneeded audit_version 1.0 {package provide audit_version 1.0}
            package ifneeded audit_version 2.0a1 {package provide audit_version 2.0a1}
            package require audit_version
        }
    }
    set preference [array get ::env TCL_PKG_PREFER_LATEST]
    unset -nocomplain ::env(TCL_PKG_PREFER_LATEST)
    interp create cold
    set ::env(TCL_PKG_PREFER_LATEST) {}
    interp create opted_in
    interp create -safe safe_opted_in
    unset ::env(TCL_PKG_PREFER_LATEST)
    interp create cold_again
    array set ::env $preference
    puts [list [pick cold] [pick opted_in] [pick safe_opted_in] [pick cold_again]]
}
