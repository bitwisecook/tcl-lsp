lappend auto_path [file join $::env(TCLLIB_2_0_DIR) modules]
package require clay
package require tool

foreach {definer class} {
    ::oo::define ::CoreInlineTiming
    ::clay::define ::ClayInlineTiming
    ::tool::define ::ToolInlineTiming
} {
    if {$definer eq "::oo::define"} {
        oo::class create $class {}
    } else {
        $definer $class {}
    }
    foreach {member script} {
        constructor {constructor {} {set ::constructor_ran 1}}
        destructor {destructor {set ::destructor_ran 1}}
        method {method later {} {set ::method_ran 1}}
        self {self method classLater {} {set ::self_ran 1}}
    } {
        unset -nocomplain ::${member}_ran
        set code [catch {$definer $class {*}$script} message]
        puts [list $definer $member $code [info exists ::${member}_ran] $message]
    }
    set object [$class new]
    $object later
    $class classLater
    $object destroy
    puts [list $definer invoked $::constructor_ran $::destructor_ran $::method_ran $::self_ran]
}
oo::object create ::StandaloneInlineTiming
unset -nocomplain ::object_method_ran
oo::objdefine ::StandaloneInlineTiming method later {} {set ::object_method_ran 1}
puts [list ::oo::objdefine method 0 [info exists ::object_method_ran] {}]
::StandaloneInlineTiming later
puts [list ::oo::objdefine invoked $::object_method_ran]
