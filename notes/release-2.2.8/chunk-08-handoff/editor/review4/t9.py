from drv import *
import sys,time
def app(t,ed):
    L=[0]
    for i,c in enumerate(t):
        if c=='\n':L.append(i+1)
    o=lambda p:L[p['line']]+p['character']
    for e in sorted(ed,key=lambda e:-o(e['range']['start'])): t=t[:o(e['range']['start'])]+e['newText']+t[o(e['range']['end']):]
    return t
def ren(b,docs,at,name,occ=0,new='fresh',edits={},delay=2):
    s=S(b)
    for u,t in docs.items(): s.open('file:///tmp/rr/'+u,t)
    time.sleep(delay)
    d=dict(docs)
    for i,(u,t) in enumerate(edits.items()): s.change('file:///tmp/rr/'+u,t,2);d[u]=t
    off=-1
    for _ in range(occ+1): off=d[at].index(name,off+1)
    r=s.req('textDocument/rename',dict(textDocument=dict(uri='file:///tmp/rr/'+at),position=pos(d[at],off+1),newName=new))
    s.kill()
    if 'error' in r: return r['error']
    if not r['result']: return None
    return {u:app(d[u],r['result']['changes'].get('file:///tmp/rr/'+u,[])) for u in d}
if __name__=='__main__':
    b=sys.argv[1]
    print(ren(b,{'lib.tcl':'proc helper {} {return 1}\n','main.tcl':'namespace eval ::x {source lib.tcl}\nnamespace eval ::y {source lib.tcl}\nputs [::x::helper]\nputs [::y::helper]\n'},'main.tcl','helper'))
    print(ren(b,{'lib.tcl':'proc helper {} {return 1}\n','main.tcl':'namespace eval ::x {source lib.tcl}\nputs [::x::helper]\n'},'main.tcl','helper'))
    ch={'main.tcl':'set zz 1\n'}
    for i in range(1,7): ch['f%d.tcl'%i]=('namespace eval n%d {source f%d.tcl}\n'%(i,i+1) if i<6 else 'proc helper {} {return 1}\n')
    print(ren(b,ch,'main.tcl','helper',edits={'main.tcl':'namespace eval ::x {source f1.tcl}\nputs [::x::n1::n2::n3::n4::n5::helper]\n'},delay=1))
