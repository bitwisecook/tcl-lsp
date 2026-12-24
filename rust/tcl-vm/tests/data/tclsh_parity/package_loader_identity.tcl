foreach name {Tcl tcl TclOO tcl::oo} {
    set version [package provide $name]
    set loader {}
    if {$version ne {}} {set loader [package ifneeded $name $version]}
    puts [list core $name [expr {$version ne {}}] [package versions $name] $loader]
}

package ifneeded identity 2.0 {package provide identity 2.0}
package ifneeded identity 01.0 {error original}
package ifneeded identity 1.0.0 {package provide identity 1.0}
puts [list versions [package versions identity]     bare [package ifneeded identity 1] equivalent [package ifneeded identity 0001.00]]
puts [list selected [package require -exact identity 1]]
package provide provided_only 4.0
puts [list provided_only [package versions provided_only]]
package forget identity
puts [list forgotten [package versions identity]]

if {[package vcompare [info tclversion] 9.0] >= 0} {
    package ifneeded suffix 1.2+first {error original}
    package ifneeded suffix 1.2.0+second {package provide suffix 1.2}
    puts [list suffixes [package versions suffix]         bare [package ifneeded suffix 1.2] other [package ifneeded suffix 1.2+other]]
    puts [list suffix_selected [package require -exact suffix 1.2+other]]
}
