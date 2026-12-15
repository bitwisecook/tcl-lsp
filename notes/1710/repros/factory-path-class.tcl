package require Tk 9.1
namespace eval shim {oo::class create tk {self method attribtable {args} {return swallowed}}}
namespace eval app {
    namespace path ::shim; tk attribtable attrs; catch {attrs pathnames}
}
