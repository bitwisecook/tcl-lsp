import re
s=open('perf2r.py').read()
i=s.index("C=[]\n"); j=s.index("sel=sys.argv")
new='''C=[]
def add(n,f):
  for k in f[1]: C.append((f'{n}-{k}',f[0](k)))
B=lambda k:'proc f {x} {\\n  set y [string length $x]\\n  puts "[lindex $x 0]"\\n}\\n'*k+'set c [string le| a]\\n'
add('bigopen',(lambda k:'set c $a(\\n'+B(k),(100,1000)))
add('bigok',(lambda k:'set c $a(x)\\n'+B(k),(100,1000)))
'''
open('bigr.py','w').write(s[:i]+new+s[j:])
