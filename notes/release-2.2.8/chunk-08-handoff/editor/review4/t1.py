from drv import *
import glob
A=S('../srv-rust');B=S('./srvB')
def c(t,**k):
    print(comp(A,t,**k),comp(B,t,**k),repr(t)[:150])
c('set c [string le abc]\n')
c('puts [string le')
c('proc p {string} {uplevel 1 $string}\nset c [string le abc]\n')
c('puts [eval {rename string {}}]\nset c [string le abc]\n')
c("if {(((($a([string le} {}\n")
