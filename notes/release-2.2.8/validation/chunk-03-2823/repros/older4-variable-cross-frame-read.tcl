namespace eval nq {}
namespace eval nq {
    variable v {puts clean}
    set v [gets stdin]
}
eval $::nq::v
