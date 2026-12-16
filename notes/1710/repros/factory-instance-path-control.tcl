# tcl-dialect: tcl9.1
package require Tk 9.1
oo::class create C {method attribtable args {return swallowed}}
namespace eval shim {C create tk}
namespace eval app {
    namespace path ::shim
    tk attribtable attrs
    attrs pathnames
}
