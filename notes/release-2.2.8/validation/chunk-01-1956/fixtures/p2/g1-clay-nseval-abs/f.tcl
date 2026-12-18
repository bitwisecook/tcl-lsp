# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    clay::define ::other::Foo {
        method m {x} {return [my n $x]}
    method n {x} {return $x}
    }
}
set o [::other::Foo new]
$o m 1
