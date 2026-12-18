# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    clay::define [namespace current]::Foo {
        method m {x} {return [my n $x]}
    method n {x} {return $x}
    }
    set o [Foo new]
}
