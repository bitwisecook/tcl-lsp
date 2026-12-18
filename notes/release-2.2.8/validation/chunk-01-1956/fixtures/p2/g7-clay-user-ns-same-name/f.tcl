# tcl-dialect: tcl8.6
package require clay
namespace eval user {
    namespace eval clay {
        proc define {n b} { clay::define $n $b }
    }
}
user::clay::define Foo {
    method m {} {return 1}
}
