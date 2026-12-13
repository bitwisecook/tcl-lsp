proc providePackage {name args} {
    package provide $name 1.0
    package ifneeded $name 2.0 {puts loader; package provide p 2.0}
}
package unknown providePackage
puts [list [catch {package require p 2.0} result] $result]
puts [list provided [package provide p]]
