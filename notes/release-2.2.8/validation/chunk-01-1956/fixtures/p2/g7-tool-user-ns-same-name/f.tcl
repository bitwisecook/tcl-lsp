# tcl-dialect: tcl8.6
package require tool
namespace eval user {
    namespace eval tool {
        proc define {n b} { tool::define $n $b }
    }
}
user::tool::define Foo {
    method m {} {return 1}
}
