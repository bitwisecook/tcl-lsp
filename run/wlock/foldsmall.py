"""fold.py SERVER SEED N: random edits with wide characters, then foldingRange / symbols / tokens: an 'error ... panicked' answer is a fault; the text is cut down to few lines"""
import sys,os
A=sys.argv[:];os.environ.update(FILES='1',END='compare');sys.argv=[A[0],A[1],A[2],'0']
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'storm.py')).read().split("for f in F[:N]:OPEN.add(f)")[0];exec(src);stop[0]=1
L=sorted(p for p in pathlib.Path('/tmp/steward/tcllib-src/modules').rglob('*.tcl') if 800<p.stat().st_size<9000 and p.name!='pkgIndex.tcl');PK.unlink(missing_ok=True);seen=collections.Counter();k=0
def err(t,m='foldingRange'):
    global k
    k+=1;u=f'file:///t/z{k}.tcl';s.note('textDocument/didOpen',{'textDocument':{'uri':u,'languageId':'tcl','version':1,'text':t}});r=s.req('textDocument/'+m,{'textDocument':{'uri':u}},60);s.note('textDocument/didClose',{'textDocument':{'uri':u}})
    return r['error']['message'] if isinstance(r,dict) and 'panick' in str(r.get('error','')) else None
E='\U0001F600';H=['proc p {} {%s','proc p {} {\n  set a 1\n%s','namespace eval n {\n proc q {} {\n  puts "a%s','if {$a} {\n set b 1\n } else %s','if {$a} {\n set b\n} %s {\n x\n}','set x "a\n b%s','set x [foo\n b%s','# a\n# b%s','proc p {} {\n a\n}%s','proc p {} {\n a\n}%s\nset y 1\n','namespace eval n {\n proc q {} {\n  a\n}%s\n}\n','oo::class create C {\n method m {} {\n  x\n }%s\n}\n','switch $x {\n a {\n b\n }%s\n}','proc p {} {\n a\n%s}\n','proc p {a\n b%s} {\n x\n}','namespace ensemble create -map {\n a b\n%s}\n','namespace eval n {\n a\n%s}\nx','set x {\n a\n%s}\n','set x {\n a\n b}%s\n','set x [list\\\n a%s]\n','foo {%s\n a\n}\n','foo {\n a\n} {%s}\n','#region%s\na\n#endregion%s\n']
for h in H:
    for z in(E,E+'x','x'+E,'"'+E,E+'"',E+'}','}'+E,'{'+E,E+'\n',E+']','['+E):
        for m in('foldingRange','documentSymbol','semanticTokens/full'):
            x=h.replace('%s',z);e=err(x,m)
            if e:seen[m]+=1;print(m,repr(x),e[-120:]) if seen[m]<8 else None
print(dict(seen));s.p.kill();shutil.rmtree(W)
