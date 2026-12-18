# tcl-dialect: tcl8.6
package require clay
namespace eval ::audit {
    namespace eval clay {
        proc define args {return local}
    }
    proc mk {} {
        clay::define Ghost {
            method ping {} {return impossible}
        }
    }
    mk
    puts [info object isa class ::audit::Ghost]
}
