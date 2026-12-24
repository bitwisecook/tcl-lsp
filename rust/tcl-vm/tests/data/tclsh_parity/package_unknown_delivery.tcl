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
proc conflicting {name args} {
    package provide $name 1.0
    package ifneeded $name 2.0 {set ::marker yes}
}
package unknown conflicting
set marker no
set code [catch {package require conflict_loader 2.0} result]
puts [list conflict_loader $code $result [package provide conflict_loader] $marker]

proc wrong_result {name args} {return -code break}
package unknown wrong_result
set code [catch {package require bad_result} result]
puts [list bad_result $code $result $::errorCode]

proc retry_discovery {name args} {
    package ifneeded $name 2.0 {incr ::retry_calls}
}
package unknown retry_discovery
set retry_calls 0
for {set attempt 0} {$attempt < 2} {incr attempt} {
    set code [catch {package require retry 2.0} result]
    puts [list retry $code $result [package provide retry] $retry_calls]
}
