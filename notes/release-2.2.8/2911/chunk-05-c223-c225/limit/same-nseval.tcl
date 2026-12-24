proc work {} {
interp create c
interp delete c
namespace eval n {interp eval c {set y 1}}
}
work
