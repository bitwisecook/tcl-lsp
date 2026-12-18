# tcl-dialect: tcl8.6
package require clay
namespace eval ns {
    namespace eval sub {}
    clay::define sub::Foo {
        method m {x} {return [my n $x]}
    method n {x} {return $x}
    }
}
set o [ns::sub::Foo new]
$o m 1
