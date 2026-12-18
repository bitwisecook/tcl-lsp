# tcl-dialect: tcl8.6
package require clay
namespace eval foo {
    namespace eval clay {
        proc define {n b} {return $n}
    }
    clay::define Ghost {
        method m {} {return 1}
    }
}
