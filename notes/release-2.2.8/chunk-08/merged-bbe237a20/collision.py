import sys,pathlib,tempfile
src=open('ren.py').read().split('def one(')[0]; srv0=sys.argv[1]; sys.argv+=['1']; exec(src)
def run(fs,f,needle,off):
    with tempfile.TemporaryDirectory() as t:
        t=pathlib.Path(t).resolve()
        for k,v in fs.items(): (t/k).write_text(v)
        c=C(); c.req('initialize',{'processId':None,'rootUri':t.as_uri(),'workspaceFolders':[{'uri':t.as_uri(),'name':'w'}],'capabilities':{}}); c.w({'method':'initialized','params':{}})
        for k in fs: c.w({'method':'textDocument/didOpen','params':{'textDocument':{'uri':(t/k).as_uri(),'languageId':'tcl','version':1,'text':fs[k]}}})
        s=fs[f]; at=s.index(needle)+off; line=s.count('\n',0,at); col=at-s.rfind('\n',0,at)-1
        r=c.req('textDocument/rename',{'textDocument':{'uri':(t/f).as_uri()},'position':{'line':line,'character':col},'newName':'fresh'}); c.p.kill()
        if 'error' in r: return 'refused: '+r['error']['message'].replace(t.as_uri(),'')[:120]
        return {k.rsplit('/',1)[1]:len(v) for k,v in ((r['result'] or {}).get('changes',{})).items()} or 'none'
part='proc helper {} {return h}\n'
main='namespace eval a {source part.tcl}\nnamespace eval b {source part.tcl}\nnamespace eval b {proc fresh {} {return other}}\nputs [a::helper][b::helper][b::fresh]\n'
local='namespace eval a {proc helper {} {return h}}\nputs [a::helper]\n'
nofresh=main.replace('namespace eval b {proc fresh {} {return other}}\n','').replace('[b::fresh]','')
print('decl in part, collides   ',run({'part.tcl':part,'main.tcl':main},'part.tcl','helper',1))
print('call in main, collides   ',run({'part.tcl':part,'main.tcl':main},'main.tcl','a::helper',4))
print('local decl, collides     ',run({'part.tcl':part,'main.tcl':main.replace('puts','#puts'),'local.tcl':local},'local.tcl','helper',1))
sep={'part.tcl':part,'main.tcl':nofresh,'other.tcl':'namespace eval b {proc fresh {} {return other}}\n','local.tcl':local}
print('local decl, fresh in 4th ',run(sep,'local.tcl','helper',1))
print('decl in part, fresh in 3rd',run(sep,'part.tcl','helper',1))
print('no collision             ',run({'part.tcl':part,'main.tcl':nofresh,'local.tcl':local},'local.tcl','helper',1))
print('$::n  ',run({'x.tcl':'namespace eval a {}\nnamespace eval b {}\nforeach ::n {a::work b::work} {proc $::n {} {return hit}}\nputs [a::work][b::work]\n'},'x.tcl','[a::work',4))
print('${N::n}',run({'x.tcl':'namespace eval a {}\nnamespace eval b {}\nnamespace eval N {}\nforeach N::n {a::work b::work} {proc ${N::n} {} {return hit}}\nputs [a::work][b::work]\n'},'x.tcl','[a::work',4))
