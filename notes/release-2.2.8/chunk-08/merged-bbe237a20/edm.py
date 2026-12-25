"""usage: edm.py SERVER. The issue programs of 3511 3264 3263 3459 3248 3017 3227 3170 on one server."""
import sys,pathlib,tempfile,subprocess
src=open('ren.py').read().split('def one(')[0]; sys.argv+=['1']; exec(src)
def pos(s,at): return {'line':s.count('\n',0,at),'character':at-s.rfind('\n',0,at)-1}
def apply(s,ed):
    L=s.split('\n'); off=lambda p:sum(len(x)+1 for x in L[:p['line']])+p['character']
    for e in sorted(ed,key=lambda e:-off(e['range']['start'])): s=s[:off(e['range']['start'])]+e['newText']+s[off(e['range']['end']):]
    return s
def tcl(fs,run):
    with tempfile.TemporaryDirectory() as t:
        for k,v in fs.items(): (pathlib.Path(t)/k).write_text(v)
        r=subprocess.run(['tclsh8.6',run],cwd=t,capture_output=True,text=True,timeout=20); return r.stdout+'|'+r.stderr[:60]
class W:
    def __init__(s,fs,opened,extra={}):
        s.t=tempfile.TemporaryDirectory(); s.r=pathlib.Path(s.t.name).resolve(); s.fs=fs
        for k,v in {**fs,**extra}.items(): (s.r/k).parent.mkdir(parents=True,exist_ok=True); (s.r/k).write_text(v)
        s.c=C(); s.c.req('initialize',{'processId':None,'rootUri':s.r.as_uri(),'workspaceFolders':[{'uri':s.r.as_uri(),'name':'w'}],'capabilities':{'textDocument':{'codeAction':{'codeActionLiteralSupport':{'codeActionKind':{'valueSet':['refactor']}}}}}})
        s.c.w({'method':'initialized','params':{}})
        for k in opened: s.c.w({'method':'textDocument/didOpen','params':{'textDocument':{'uri':s.u(k),'languageId':'tcl','version':1,'text':fs[k]}}})
    def u(s,k): return (s.r/k).as_uri()
    def ask(s,m,k,at,**x): return s.c.req('textDocument/'+m,{'textDocument':{'uri':s.u(k)},'position':pos(s.fs[k],at),**x})
    def rename(s,k,needle,off=0):
        r=s.ask('rename',k,s.fs[k].index(needle)+off,newName='fresh')
        if 'error' in r: return 'refused: '+r['error']['message'][:80]
        ch=(r['result'] or {}).get('changes',{}); return {f:apply(v,ch.get(s.u(f),[])) for f,v in s.fs.items()}
    def end(s): s.c.p.kill(); s.t.cleanup()
bad=0
def say(n,ok,d=''):
    global bad; bad+=not ok; print(('right ' if ok else 'WRONG ')+n,'' if ok else d)
def ren(n,fs,opened,k,needle,off,run,extra={},times=3):
    for _ in range(times):
        w=W(fs,opened,extra); o=w.rename(k,needle,off); w.end()
        ok=isinstance(o,dict) and o!=fs and all('helper' not in v for v in o.values()) and tcl(fs,run)==tcl(o,run) and not tcl(o,run).split('|',1)[1]
        if not ok: break
    say(n,ok,o)
glob={'x.tcl':'namespace eval n {\n    proc ::helper {} {return global}\n    proc u {} {::helper}\n}\nputs [::helper][n::u]\n'}
ren('3511 from the definition',glob,['x.tcl'],'x.tcl','::helper',2,'x.tcl'); ren('3511 from a call',glob,['x.tcl'],'x.tcl','[::helper',3,'x.tcl')
two={'lib.tcl':'proc helper {} {return 1}\nproc other {} {helper}\n','main.tcl':'namespace eval ::x {source lib.tcl}\nnamespace eval ::y {source lib.tcl}\nputs [::x::helper]\nputs [::y::helper]\nputs [::y::other]\n'}
for k,nd,o in (('lib.tcl','helper',0),('main.tcl','::x::helper',6),('main.tcl','::y::helper',6)): ren(f'3264 {k} {nd}',two,list(two),k,nd,o,'main.tcl')
pack={'.tcl-lsp/mylib.tclspec':'speclib mylib 1.0 {\n    command custom {\n        arity 1\n        arg 0 -role Body\n    }\n}\n'}
pk={'a.tcl':'namespace eval ::pkg { variable version 1; proc helper {} {return 1} }\nproc custom s {uplevel 1 $s}\n','b.tcl':'source a.tcl\ncustom {puts [::pkg::helper]}\n'}
for op in (['a.tcl','b.tcl'],['a.tcl']):
    ren(f'3263 rename, {len(op)} open',pk,op,'a.tcl','helper',1,'b.tcl',pack)
    ok=True
    for _ in range(3):
        w=W(pk,op,pack); r=w.ask('references','a.tcl',pk['a.tcl'].index('helper'),context={'includeDeclaration':True}); w.end(); got=sorted(x['uri'].rsplit('/',1)[1] for x in r['result'] or []); ok&=got==['a.tcl','b.tcl']
    say(f'3263 references, {len(op)} open',ok,got)
rf={'a.tcl':'namespace eval ::pkg { proc helper {} {} }\n','b.tcl':'source a.tcl\nputs [::pkg::helper]\n'}
for op in (['a.tcl'],['a.tcl','b.tcl']):
    ok=True
    for _ in range(6):
        w=W(rf,op); r=w.ask('references','a.tcl',rf['a.tcl'].index('helper'),context={'includeDeclaration':True}); w.end(); got=sorted(x['uri'].rsplit('/',1)[1] for x in r['result'] or []); ok&=got==['a.tcl','b.tcl']
    say(f'3459 references at once, {len(op)} open',ok,got); ren(f'3248 rename at once, {len(op)} open',rf,op,'a.tcl','helper',1,'b.tcl',times=6)
# 3248: the peer moved by an edit just before the rename
w=W(rf,['a.tcl','b.tcl']); ok=True
for v in range(2,12):
    t='# moved\n'*v+rf['b.tcl']; w.c.w({'method':'textDocument/didChange','params':{'textDocument':{'uri':w.u('b.tcl'),'version':v},'contentChanges':[{'text':t}]}}); w.fs={**rf,'b.tcl':t}
    o=w.rename('a.tcl','helper',1); ok&=isinstance(o,dict) and o['b.tcl']==t.replace('helper','fresh')
w.end(); say('3248 rename after an edit of the caller, 10 times',ok,o)
# 3227
for word in ('::fwk::test_step','fwk::test_step'):
    s='# tcl-lsp: stubs-begin\n# tcl-lsp: stub ::fwk::test_step {description command:body}\n# tcl-lsp: stubs-end\n\nproc ::fwk::test_step {description command} {\n    uplevel 1 $command\n}\n\n%s "Example" {\n    set value 10\n    puts $value\n}\n'%word
    w=W({'x.tcl':s},['x.tcl']); leg=None; r=w.c.req('textDocument/semanticTokens/full',{'textDocument':{'uri':w.u('x.tcl')}})['result']['data']; w.end()
    l=c=0; at=[]
    for i in range(0,len(r),5):
        l+=r[i]; c=r[i+1]+(0 if r[i] else c); at.append((l,c,r[i+2],r[i+3]))
    kinds={(a,b,n):k for a,b,n,k in at}; ok=(9,4,3) in kinds and (10,4,4) in kinds and not any(a in (9,10) and b==0 for a,b,_,_ in at)
    say(f'3227 {word}',ok,[x for x in at if x[0] in (8,9,10,11)])
# 3170
def acts(s,a,b):
    w=W({'x.tcl':s},['x.tcl']); r=w.c.req('textDocument/codeAction',{'textDocument':{'uri':w.u('x.tcl')},'range':{'start':pos(s,a),'end':pos(s,b)},'context':{'diagnostics':[]}}); w.end(); return [x['title'] for x in r.get('result') or [] if 'disabled' not in x]
for inner in ('apply {{} {info level}}','namespace eval ::ns {info level}','string length abc'):
    s='proc f {a} {\n    puts [%s]\n}\nproc g {} {\n    f 1\n}\ng\n'%inner; i=s.index('f 1'); t=acts(s,i,i); has=any('nline' in x for x in t); say(f'3170 inline {inner}',has==inner.startswith('string'),t)
    s='proc g {} {\n    set x 1\n    puts [%s]\n    puts $x\n}\ng\n'%inner; i=s.index('puts'); t=acts(s,i,s.index('\n',i)); has=any('xtract' in x and 'proc' in x for x in t); say(f'3170 extract {inner}',has==inner.startswith('string'),t)
print(bad,'wrong')
