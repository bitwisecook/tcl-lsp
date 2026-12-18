set ::x {puts clean}
namespace eval nq {
    global x
    set x [gets stdin]
    eval $::x
}
