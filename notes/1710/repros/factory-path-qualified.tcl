package require Tk 9.1
namespace eval shim {proc tk {args} {return swallowed}}
namespace eval app {
    namespace path ::shim
    ::tk attribtable attrs
    attrs pathnames
}
