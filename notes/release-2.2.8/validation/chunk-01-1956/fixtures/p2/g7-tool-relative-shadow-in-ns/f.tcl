# tcl-dialect: tcl8.6
package require tool
namespace eval foo {
    namespace eval tool {
        proc define {n b} {return $n}
    }
    tool::define Ghost {
        method m {} {return 1}
    }
}
