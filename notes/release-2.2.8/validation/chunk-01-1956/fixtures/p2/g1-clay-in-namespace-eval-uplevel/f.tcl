# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    uplevel #0 {
        clay::define Foo {
            method m {x} {return [my n $x]}
    method n {x} {return $x}
        }
    }
}
[Foo new] m 1
