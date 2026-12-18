# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    variable cfg
    clay::define Foo {
        method m {} {variable cfg; return $cfg}
    }
}
