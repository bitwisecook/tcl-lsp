# A method whose object, class or namespace goes while it runs.
if {[info commands ::oo::class] eq {}} {puts none; exit}
oo::class create c1 {method m1 {} {lappend ::r c1}; method m2 args {}; destructor {lappend ::r d1}}
oo::class create c2 {superclass c1
 method m1 {} {rename [self] {}; foreach s {next {nextto c1} {nextto c2} {nextto oo::object} {self next} {self object} {self class} {self call} {self namespace} {my m2} {my foo} self {self method} {self target} {nextto c1 a} {next a}} {puts "$s: [catch {uplevel 0 $s} m] $m $::errorCode"}}
 method m3 {} {my destroy; foreach s {next {nextto c1} {self next} {my m2} self} {puts "$s: [catch {uplevel 0 $s} m] $m $::errorCode"}}
 method m4 {} {namespace delete [self namespace]; foreach s {next {nextto c1} {self next} self} {puts "$s: [catch {uplevel 0 $s} m] $m $::errorCode"}}
 method m5 {} {c2 destroy; foreach s {next {nextto c1} {self next} {self class} {self call} self} {puts "$s: [catch {uplevel 0 $s} m] $m $::errorCode"}}
 destructor {lappend ::r d2; puts D:[catch {self next} m]$m; next}
}
c2 create o; puts [catch {o m1} m]$m
c2 create o; puts [catch {o m3} m]$m
c2 create o; puts [catch {o m4} m]$m
c2 create o; puts [catch {o m5} m]$m
puts $r
rename c1 {}
    oo::class create c1 { method m1 {} { lappend ::result c1::m1 } }
    oo::class create c2 { superclass c1
	destructor { lappend ::result c2::destructor; my m1; lappend ::result /c2::destructor }
	method m1 {} { lappend ::result c2::m1; rename [self] {}; lappend ::result no-self; next; lappend ::result /c2::m1 }
    }
    c2 create o
    lappend ::result [catch {o m1} msg] $msg
puts $::result
