# tcl-dialect: tcl8.6
package require tool
namespace eval ::audit {
    namespace eval tool {
        proc define args {return local}
    }
    tool::define Ghost {
        method m {} {return 1}
    }
    ::tool::define Real {
        method m {} {return 1}
    }
}
