lappend auto_path [file join $::env(TCLLIB_2_0_DIR) modules]
package require clay

namespace eval ::FactoryCase {
    clay::define Widget {
        method connect {value} {
            return [list first $value]
        }
        method invoke {} {
            return [uplevel #0 [namespace code [list my connect sample]]]
        }
    }
}

::FactoryCase::Widget create handle
puts [list [info object class handle] [handle invoke]]
clay::define ::FactoryCase::Widget {
    method connect {value} {
        return [list second $value]
    }
}
puts [list [info object class handle] [handle invoke]]
