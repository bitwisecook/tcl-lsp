# tcl-dialect: tcl8.6
package require clay
namespace eval ::audit {
    namespace eval clay {
        proc define args {return local}
    }
    clay::define Ghost {
        method m {} {return 1}
    }
    ::clay::define Real {
        method m {} {return 1}
    }
}
