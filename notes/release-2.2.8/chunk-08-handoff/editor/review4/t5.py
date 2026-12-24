from drv import *
A=S('../srv-rust');B=S('./srvB')
def c(t,**k):
    a,b=comp(A,t,**k),comp(B,t,**k)
    print('%-5s %-5s %s'%(a,b,'<<<' if a!=b else '   '),repr(t)[:260])
M='oo::class create C {%s\nmethod n {} {set c [string le abc]}}\n'
print('--- methods: want withheld')
for x in ['constructor {} {proc string {a b} {}}','constructor {} {interp alias {} [self namespace]::string {} foo}','constructor {} {rename foo [self namespace]::string}','constructor {} {rename foo [namespace current]::string}','constructor {} {proc [namespace current]::string {a b} {}}','constructor {ns} {proc ${ns}::string {a b} {}}','constructor {ns} {proc $ns\\::string {a b} {}}',
'constructor {} {namespace path ::other}','constructor {} {namespace path [list ::other {*}[namespace path]]}','constructor {} {namespace eval [self namespace] {namespace path ::other}}','constructor {} {namespace import ::other::*}','constructor {} {namespace import ::other::string}','constructor {} {namespace import [my src]::*}','constructor {} {my eval {proc string {} {}}}','constructor {} {source helpers.tcl}','constructor {} {eval $::body}',
'constructor {} {link string}','constructor {} {link {string foo}}','constructor {} {oo::objdefine [self] forward string foo; link string}','constructor {} {foreach n {string list} {proc $n args {}}}','constructor {} {foreach n {string list} {proc [self namespace]::$n args {}}}','constructor {} {set n string; proc $n args {}}','constructor {} {namespace unknown foo}','method string {} {}','forward string foo','constructor {} {coroutine string foo}','constructor {} {coroutine [self namespace]::string foo}','constructor {} {interp create string}','constructor {} {C create string}','constructor {} {C create [self namespace]::string}','constructor {} {oo::object create string}','constructor {} {D create string}','constructor {} {set o [D create [self namespace]::string]}','definitionnamespace foo','superclass Other','mixin Other','constructor {} {namespace ensemble create -command string}','constructor {} {namespace ensemble create -command [self namespace]::string}','constructor {} {eval "proc \\"string\\" {a b} {}"}','constructor {} {my variable x; upvar 0 x string}']:
    c(M%x)
print('--- external, guarded')
c(M%''+'namespace eval ::other {proc string {a b} {}}\n')
c(M%''+'proc [info object namespace [C new]]::string {a b} {}\n')
c(M%''+'set ns [info object namespace [C new]]\nproc ${ns}::string {a b} {}\n')
c(M%''+'set ns [info object namespace [C new]]\nnamespace eval $ns {proc string {a b} {}}\n')
c(M%''+'set ns [info object namespace [C new]]\nnamespace eval $ns {namespace path ::other}\n')
c(M%''+'set ns [info object namespace [C new]]\nset ${ns}::x 1; interp alias {} ${ns}::string {} foo\n')
c(M%''+'set ns [info object namespace [C new]]\nset n ${ns}::string; proc $n {a b} {}\n')
c(M%''+'set ns [info object namespace [C new]]\nnamespace eval $ns {source x.tcl}\n')
c(M%''+'set ns [info object namespace [C new]]\nforeach n {string list} {proc ${ns}::$n {a b} {}}\n')
c(M%''+'D create [info object namespace [C new]]::string\n')
c('namespace eval ::other {proc string {a b} {}; namespace export *}\n'+M%'constructor {} {namespace path ::other}')
c('oo::define ::oo::object method z {} {}\n'+M%'')
c('namespace eval ::oo::Helpers {proc string {a b} {}}\n'+M%'')
c('set h ::oo::Helpers; proc ${h}::string {a b} {}\n'+M%'')
c('namespace eval ::oo::Helpers {namespace import ::other::string}\n'+M%'')
c('namespace eval ::oo::Helpers {namespace path ::other}\n'+M%'')
c('oo::class create C {method n {} {proc string {a b} {}\nset c [string le abc]}}\n')
c('oo::class create C {method n {} {eval $x\nset c [string le abc]}}\n')
c('oo::class create C {method n {} {namespace path ::other\nset c [string le abc]}}\n')
c('oo::class create C {method n {} {namespace eval m {set c [string le abc]}}}\n')
c('namespace eval ns {namespace path ::other\noo::class create C {method n {} {set c [string le abc]}}}\n')
c('oo::class create C {method n {} {namespace eval m {set c [string le abc]}\nproc string {} {}}}\n')
