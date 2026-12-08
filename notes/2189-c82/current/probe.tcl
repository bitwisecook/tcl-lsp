proc childPreference {} {
    set ip [interp create]
    set result [$ip eval {package prefer}]
    interp delete $ip
    return $result
}
unset -nocomplain ::env(TCL_PKG_PREFER_LATEST)
puts [list clear [childPreference]]
set ::env(TCL_PKG_PREFER_LATEST) stable
puts [list upstream-13.1 [childPreference]]
set old [interp create]
puts [list initial [$old eval {package prefer}]]
unset ::env(TCL_PKG_PREFER_LATEST)
puts [list existing-after-clear [$old eval {package prefer}] recreated-after-clear [childPreference]]
set ::env(TCL_PKG_PREFER_LATEST) {}
puts [list existing-after-set [$old eval {package prefer}] recreated-after-set [childPreference]]
interp delete $old
unset -nocomplain ::env(TCL_PKG_PREFER_LATEST)
