# tcl-dialect: tcl9.1
package require Tk
namespace eval shim {tk attribtable table}
namespace eval app {
    namespace path ::shim
    table names
    ::shim::table names
}
