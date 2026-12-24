import sys,itertools;sys.path.insert(0,'../w299');import val,subprocess,re
b=subprocess.run(['gh','api','repos/bitwisecook/tcl-lsp/issues/3160','--jq','.body'],capture_output=True,text=True).stdout.replace('\r','')
P={f'iss{n}':m for n,m in enumerate(re.findall(r'```tcl\n(.*?)\n```',b,re.S))}
nm={'a::b':'a::b','::a::b':'::a::b','gg':'g','::g':'::g'}
wr={'set':'set {n} 7','incr':'incr {n}','app':'append {n} z','uns':'unset {n}; set {n} 6','upv':'upvar #0 {n} q; set q 8'}
for (k,n),(w,W),wh in itertools.product(nm.items(),wr.items(),('top','proc','ns','two')):
    pr='namespace eval ::a {variable b 0}\n'
    g=n if n.startswith('::') else '::'+n
    if wh=='top':s=f'proc w {{}} {{{W.format(n=g)}}}\nset {n} 1\nw\nputs [set {n}]\nset {n} 2\nw\nputs ${n}'
    elif wh=='proc':s=f'proc w {{}} {{{W.format(n=g)}}}\nproc r {{}} {{set {g} 1; w; puts ${g}; set {g} 3; w; return ${g}}}\nputs [r]\nputs ${g}'
    elif wh=='ns':s=f'proc w {{}} {{{W.format(n=g)}}}\nnamespace eval ::z {{set {g} 1; ::w; puts ${g}; set {g} 2; puts ${g}}}\nputs ${g}'
    else:s=f'proc w {{}} {{{W.format(n=g)}}}\nproc v {{}} {{w}}\nset {n} 1\nputs ${n}\nset {n} 4\nv\nputs ${n}'
    P[f'{k}.{w}.{wh}']=pr+s
val.go(P,sys.argv[1:],('8.4','8.6','9.0'))
