# tcl-dialect: tcl8.6
package require tool
namespace eval ns {
    namespace path ::tool
    define Foo {
        method m {} {return 1}
    }
}
