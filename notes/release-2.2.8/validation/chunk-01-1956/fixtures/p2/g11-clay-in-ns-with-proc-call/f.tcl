# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    proc helper {} {return 1}
    clay::define Foo {
        method m {} {return [helper]}
    }
    proc later {} {return 2}
}
