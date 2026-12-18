# tcl-dialect: tcl8.6
package require clay
namespace eval foo {
    namespace eval clay {}
    clay::define Real {
        method m {} {return 1}
    }
}
