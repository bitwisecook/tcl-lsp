package unknown {}
set loads 0
package ifneeded selected 2.0 {
    incr ::loads
    package provide selected 2.0
    package ifneeded neighbour 3.0 {package provide neighbour 3.0}
    error loader-failure TRACE {CUSTOM ERROR}
}
for {set i 0} {$i != 2} {incr i} {
    set status [catch {package require selected} result]
    puts [list selected $status $result $errorCode [package provide selected] [package versions selected] $loads]
    puts $errorInfo
}
proc discover {name args} {
    package provide $name 1.0
    error unknown-failure IDENT {CUSTOM DISCOVERY}
}
package unknown discover
puts [list unknown [catch {package require discovered 1.0} result] $result $errorCode [package provide discovered]]
puts $errorInfo
puts [list neighbor [package require neighbour]]
