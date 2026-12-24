import subprocess,os,re,random
S=os.path.dirname(os.path.abspath(__file__)); D=S+'/tmpc'; os.makedirs(D,exist_ok=True)
src=open(S+'/folds.py').read(); src=src[src.index("nums="):src.index("print(len(ex)")]
exec(src)
def run(t,exe,*a,n='f'):
    p=f'{D}/{n}.tcl'; open(p,'w').write(t)
    r=subprocess.run([exe,*a,p],capture_output=True,text=True,errors='replace',timeout=100); return r.stdout,r.returncode
def vals(exe):
    out={}; p=0
    while p<len(ex):
        part=ex[p:p+400]
        o,_=run(''.join('if {[catch {'+e+'} r]} {puts "\\n@%d E"} else {puts "\\n@%d O<$r>"}\n'%(k,k) for k,e in enumerate(part)),exe)
        got=re.split(r'(?:^|\n)@(\d+) ',o); d=dict(zip(map(int,got[1::2]),got[2::2]))
        n=0
        while n in d: out[part[n]]=d[n].strip('\n'); n+=1
        p+=n
        if n<len(part): p+=1
    return out
j=vals(S+'/jimsh'); t=vals('tclsh8.6')
diff=[e for e in ex if e in j and e in t and j[e][0]=='O' and t[e][0]=='O' and j[e]!=t[e] and 'srand' not in e]
print('differ',len(diff))
by={}
for e in diff: by.setdefault(' '.join(e.split()[:2]) if e.startswith('string') else e.split()[0]+(re.sub(r'[^-+*/%<>=!&|^~a-z]','',e[4:])[:4] if e.startswith('expr') else ''),[]).append(e)
random.seed(1); pick=[]
for k,v in by.items(): pick+=random.sample(v,min(4,len(v)))
print('kinds',len(by),'picked',len(pick)); print({k:len(v) for k,v in by.items()})
C=['proc p {{}} {{set v [{e}]; return "<$v>"}}; puts [p]',
'proc p {{}} {{return [{e}]}}; puts [p]',
'proc p {{}} {{set n 0; foreach x {{a b}} {{set v [{e}]; append n $v}}; return $n}}; puts [p]',
'proc p {{}} {{for {{set i 0}} {{$i < [string length [{e}]]}} {{incr i}} {{}}; return $i}}; puts [p]',
'if {{[{e}] eq {{{w}}}}} {{puts yes}} else {{puts no}}',
'proc p {{}} {{if {{[{e}] eq {{{w}}}}} {{return yes}}; return no}}; puts [p]',
'switch -exact -- [{e}] {{{{{w}}} {{puts yes}} default {{puts no}}}}',
'proc p {{}} {{set r {{}}; foreach x [list [{e}] z] {{lappend r $x}}; return $r}}; puts [p]',
'set v [{e}]; append v x; puts <$v>; set l [list $v]; puts $l',
'proc p {{}} {{set a(k) [{e}]; set d [dict create k $a(k)]; return [dict get $d k]}}; puts [p]',
'proc q {{x}} {{return <$x>}}; puts [q [{e}]]',
'puts [expr {{[string length [{e}]] + 1}}]']
n=bad=0
for e in pick:
    w=t[e][2:-1]
    for c in C:
        if w.count('{')!=w.count('}') or '\\' in w or '\0' in w: 
            if '{w}' in c: continue
        prog=c.format(e=e,w=w)+'\n'
        a=run(prog,S+'/jimsh')
        if a[1]: continue
        g,rc=run(prog,S+'/jimfix2','opt','--profile','full','--dialect','jim')
        b=run(g,S+'/jimsh'); n+=1
        if a!=b: bad+=1; print('BAD',prog.strip(),'| jim',a[0][:40].strip(),'| opt',b[0][:40].strip(),flush=True)
print(n,'runs',bad,'wrong')
