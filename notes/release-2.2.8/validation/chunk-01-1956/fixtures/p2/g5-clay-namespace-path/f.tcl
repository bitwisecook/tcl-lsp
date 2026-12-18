# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    namespace path ::clay
    define Foo {
        method m {} {return 1}
    }
}
