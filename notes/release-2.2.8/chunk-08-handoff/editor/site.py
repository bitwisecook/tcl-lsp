"""Settled two-file renames, printing the resulting text. usage: site.py SERVER"""
import sys, runpy, pathlib, tempfile, time
argv=sys.argv[:]; sys.argv=[argv[0],argv[1],'0']; m=runpy.run_path(str(pathlib.Path(__file__).with_name('renp2.py'))); C=m['C']
LIB='proc helper {} {return 1}\n'
def go(main, src, needle, off):
    with tempfile.TemporaryDirectory() as t:
        t=pathlib.Path(t).resolve(); fs={'lib.tcl':LIB,'main.tcl':main}
        for k,v in fs.items(): (t/k).write_text(v)
        c=C(); c.req('initialize',{'processId':None,'rootUri':t.as_uri(),'workspaceFolders':[{'uri':t.as_uri(),'name':'w'}],'capabilities':{}}); c.w({'method':'initialized','params':{}})
        for k in fs: c.w({'method':'textDocument/didOpen','params':{'textDocument':{'uri':(t/k).as_uri(),'languageId':'tcl','version':1,'text':fs[k]}}})
        time.sleep(3); at=fs[src].index(needle)+off; line=fs[src].count('\n',0,at); col=at-fs[src].rfind('\n',0,at)-1
        r=c.req('textDocument/rename',{'textDocument':{'uri':(t/src).as_uri()},'position':{'line':line,'character':col},'newName':'fresh'}); c.p.kill()
        if 'error' in r: return r['error']['message'][:90]
        out={}
        for k,v in ((r['result'] or {}).get('changes',{})).items():
            k=k.rsplit('/',1)[1]; ls=fs[k].split('\n')
            for e in sorted(v,key=lambda e:-e['range']['start']['character']):
                a,b=e['range']['start'],e['range']['end']; ls[a['line']]=ls[a['line']][:a['character']]+e['newText']+ls[a['line']][b['character']:]
            out[k]='\n'.join(ls)
        return out
one='namespace eval ::x {source lib.tcl}\nputs [::x::helper]\n'
two='namespace eval ::x {source lib.tcl}\nnamespace eval ::y {source lib.tcl}\nputs [::x::helper]\nputs [::y::helper]\n'
for n,main in (('one site',one),('two sites',two)):
    print(n,'from main',go(main,'main.tcl','x::helper',4)); print(n,'from lib',go(main,'lib.tcl','helper',2))
