# tcl-dialect: tcl8.6
package require tool
namespace eval foo {
    namespace eval tool {}
    tool::define Real {
        method m {} {return 1}
    }
}
