proc t {name script} { set rc [catch {uplevel #0 $script} r]; puts "$name: rc=$rc [string range $r 0 60]" }
t proc-missing {proc ip::version {a} {return x}}
t ns-after-proc-fail {namespace exists ::ip}
t rename-creates {proc f {} {return f}; rename f ::rn::f; namespace exists ::rn}
t alias-creates {interp alias {} ::al::g {} puts; namespace exists ::al}
t eval-ancestors {namespace eval a::b {}; namespace exists ::a}
t relative-in-eval {namespace eval ::q {}; namespace eval ::q {proc r::s {} {}}}
t delete-then-proc {namespace eval ::d {}; namespace delete ::d; proc ::d::x {} {}}
t mathfunc {proc ::tcl::mathfunc::myf {x} {return 1}; expr {myf(2)}}
t oo-helpers {namespace exists ::oo::Helpers}
t tcl-dict {namespace exists ::tcl::dict}
