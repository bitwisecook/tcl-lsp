proc direct_handler {name args} {
    switch -- $name {
        exact { package provide $name 2.0 }
        wrong { package provide $name 1.0 }
        loader { package ifneeded $name 2.0 { package provide loader 2.0 } }
        direct_and_load {
            package provide $name 2.0
            package ifneeded $name 2.0 { set ::unneeded yes }
        }
        fail { package provide $name 2.0; error callback-error }
    }
}
package unknown direct_handler
set unneeded no
foreach args {
    {exact 2.0}
    {wrong 2.0}
    {loader 2.0}
    {direct_and_load 2.0}
    {missing 2.0}
    {fail 2.0}
} {
    set name [lindex $args 0]
    set status [catch [linsert $args 0 package require] result]
    puts [list $name $status $result [package provide $name] $unneeded]
}
