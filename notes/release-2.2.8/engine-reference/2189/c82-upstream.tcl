proc prefer {args} {
    set ip [interp create]
    try {
        lappend res [$ip eval {package prefer}]
        foreach mode $args {
            lappend res [$ip eval [list package prefer $mode]]
        }
        return $res
    } finally {
        interp delete $ip
    }
}
set ::env(TCL_PKG_PREFER_LATEST) stable
puts [prefer]
unset -nocomplain ::env(TCL_PKG_PREFER_LATEST)
