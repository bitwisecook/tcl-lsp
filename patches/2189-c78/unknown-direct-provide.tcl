proc provide_directly {name args} {
    package provide $name 2.0
}
package unknown provide_directly
set status [catch {package require direct 2.0} result]
puts [list $status $result [package provide direct]]
