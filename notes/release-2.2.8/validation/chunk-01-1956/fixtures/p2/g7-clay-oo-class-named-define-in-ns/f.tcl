# tcl-dialect: tcl8.6
package require clay
namespace eval foo {
    oo::class create define {
        method m {} {return 1}
    }
    [define new] m
}
