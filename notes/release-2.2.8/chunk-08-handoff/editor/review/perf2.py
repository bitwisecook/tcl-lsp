import re
s=open('perf.py').read()
i=s.index("B='string le|'"); j=s.index("sel=sys.argv")
new='''
P=lambda k:nest('proc a {} {','}',k,'set y [string le| a]')+'\\n'
add('procsC',(P,(10,20,30,40)))
add('procsN',(lambda k:'proc q::z {} {'+P(k).strip()+'}\\n',(10,20,30,40)))
E=lambda k:'set x '+nest('[expr {1+','}]',k,'[string le| a]')
add('exprC',(lambda k:'proc z {} {'+E(k)+'}\\n',(25,50,100)))
add('exprN',(lambda k:'proc q::z {} {'+E(k)+'}\\n',(25,50,100)))
W=lambda k:'uplevel 1 {set c [expr {[string length $x] + 1}]}\\n'*k+'set c [string le| a]\\n}\\n'
add('wideC',(lambda k:'proc p {} {\\n'+W(k),(100,300,500)))
add('wideN',(lambda k:'proc q::p {} {\\n'+W(k),(100,300,500)))
I=lambda k:nest('[if {1+','} {}]',k,'[string le| a]')
add('ifC',(lambda k:'proc p {} {set x '+I(k)+'}\\n',(100,150)))
add('ifN',(lambda k:'proc q::p {} {set x '+I(k)+'}\\n',(100,150)))
O=lambda k:('set x $a(\\n'*k)+'[string le| a]\\n'
add('openC',(lambda k:O(k),(1000,2000)))
add('openN',(lambda k:'proc q::p {} {\\n'+O(k)+'}\\n',(1000,2000)))
'''
open('perf2r.py','w').write(s[:i]+new+s[j:])
