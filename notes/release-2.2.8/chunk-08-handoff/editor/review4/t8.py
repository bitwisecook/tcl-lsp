from drv import *
A=S('../srv-rust');B=S('./srvB')
def c(t,**k):
    a,b=comp(A,t,**k),comp(B,t,**k)
    print('%-5s %-5s %s'%(a,b,'<<<' if a!=b else '   '),repr(t)[:260])
T='\nset c [string le abc]\n'
for x in ['interp alias {} [foo]::string {} bar','interp alias {} ${n}::string {} bar','interp alias {} $n\\::string {} bar','proc [foo]::string {} {}','rename a [foo]::string','eval {interp alias {} [foo]::string {} bar}','namespace ensemble create -command [foo]::string','namespace ensemble create -command ${n}::string']:
    c(x+T); c('oo::class create C {method n {} {set c [string le abc]}}\n'+x+'\n',off=None); 
    c('oo::class create C {constructor {} {'+x+'}\nmethod n {} {set c [string le abc]}}\n')
