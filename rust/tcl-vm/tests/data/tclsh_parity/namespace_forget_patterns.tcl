# #3620: namespace forget follows an import chain to the command it names.
proc fresh {} {
    foreach n {a b c d} {catch {namespace delete $n}}
    namespace eval a {namespace export *; proc x1 {} {return a1}; proc x2 {} {return a2}; proc y {} {return ay}}
    namespace eval b {namespace import ::a::*; namespace export *}
    namespace eval c {namespace import ::b::*; namespace export *}
    namespace eval d {namespace import ::c::*}
}
proc left {ns} {lsort [info commands ::${ns}::*]}
foreach pattern {x1 x* nosuch ::a::x1 ::b::x1 ::c::x1 ::d::x1 ::a::x* ::b::x* ::a::* b::x1 a::x1 {::a::[xy]*} ::nosuch::x ::a::nosuch {} ::a:: ::x1} {
    foreach ns {b c d} {
        fresh
        puts "$ns forgets $pattern: [catch {namespace eval ::$ns [list namespace forget $pattern]} m]:$m [left b] / [left c] / [left d]"
    }
}
fresh
namespace eval c {namespace forget ::b::x1 y nosuch}
puts [left c]
fresh
rename ::b::x1 ::b::z1
namespace eval c {puts [catch {namespace forget ::b::x1} m]:$m}
puts [left c]
fresh
rename ::c::x1 ::c::own
namespace eval c {namespace forget x1}
puts [left c]
namespace eval c {namespace forget ::b::x1}
puts [left c]
namespace eval c {namespace forget own}
puts [left c]
fresh
namespace import a::x1
namespace forget x1
puts <[info commands x1]>
namespace import a::x1
namespace forget a::x1
puts <[info commands x1]>
proc mine {} {}
namespace forget mine
puts [info commands mine]
fresh
namespace eval c {proc y2 {} {}; namespace forget *}
puts [left c]
