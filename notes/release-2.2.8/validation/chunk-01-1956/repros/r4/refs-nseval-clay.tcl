# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    clay::define Foo {
        method m {x} {return $x}
    }
    set o [Foo new]
    $o m 1
}
