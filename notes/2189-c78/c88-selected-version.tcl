proc discover {name args} {
    package provide $name 2.0
    package ifneeded $name 3.0 {set ::marker yes}
}
package unknown discover
set marker no
puts [list [catch {package require witness} result] $result [package provide witness] $marker]
