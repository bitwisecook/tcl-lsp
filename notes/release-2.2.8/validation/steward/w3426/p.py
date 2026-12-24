import sys;sys.path.insert(0,'../w299');import val
V=sys.argv.pop();P={}
A={'hex':'0x10','oct':'010','dec':'10','flt':'1.50','exp':'1e3','sp':'" 7 "','neg':'-0x10','plus':'+5'}
X={'pow1':'$x ** 1','mul1':'$x * 1','mul1l':'1 * $x','add0':'$x + 0','add0l':'0 + $x','sub0':'$x - 0','div1':'$x / 1','shl0':'$x << 0','or0':'$x | 0','xor0':'$x ^ 0','neg2':'-(-$x)','uplus':'+$x','tern':'1 ? $x : 0','paren':'($x)'}
import os
A={k:A[k] for k in os.environ["K"].split()}
for a,b in A.items():
  for k,e in X.items():
    if V=='8.4' and '**' in e: continue
    P[f'{a}.{k}.var']=f'proc p x {{return [expr {{{e}}}]}}\ncatch {{p {b}}} r\nputs $r'
    P[f'{a}.{k}.con']=f'proc p {{}} {{set x {b}; return [expr {{{e}}}]}}\ncatch p r\nputs $r'
    if a!='sp': P[f'{a}.{k}.lit']=f'catch {{expr {{{e.replace("$x",b)}}}}} r\nputs $r\nproc p {{}} {{puts [expr {{{e.replace("$x",b)}}}]}}\ncatch p'
val.go(P,sys.argv[1:],(V,))
